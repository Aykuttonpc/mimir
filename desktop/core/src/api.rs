//! Sunucu uç noktaları ve oturum yenileme.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::store::Store;
use crate::{Error, Result};

/// iPhone derlemesi kendi sürümünü verir; sunucu en düşük sürümü uygulamanınkiyle karşılaştırır.
const VERSION: &str = match option_env!("MIMIR_APP_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
const TOKENS: &str = "tokens";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub access_token: String,
    pub access_expires_at: String,
    pub refresh_token: String,
}

pub struct Api {
    base: String,
    agent: ureq::Agent,
    store: Arc<Store>,
    tokens: Mutex<Option<Tokens>>,
    device_id: Mutex<Option<String>>,
}

impl Api {
    pub fn new(base: &str, store: Arc<Store>) -> Result<Self> {
        let base = format!("{}/", base.trim().trim_end_matches('/'));
        let local = ["http://localhost:", "http://127.0.0.1:"].iter().any(|p| base.starts_with(p));
        if !base.starts_with("https://") && !local {
            return Err(Error::InsecureServer);
        }
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .max_redirects(0)
            .build()
            .into();
        let tokens = store.get(TOKENS)?;
        Ok(Self { base, agent, store, tokens: Mutex::new(tokens), device_id: Mutex::new(None) })
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn set_device_id(&self, id: Option<String>) {
        *self.device_id.lock().unwrap() = id;
    }

    pub fn login(&self, username: &str, password: &str) -> Result<()> {
        let (status, body) = self.raw(
            "POST",
            "api/auth/login",
            Some(&json!({ "usernameOrEmail": username, "password": password })),
            None,
        )?;
        let tokens: Tokens = decode(check(status, body)?)?;
        self.store.put(TOKENS, &tokens)?;
        *self.tokens.lock().unwrap() = Some(tokens);
        Ok(())
    }

    pub fn signed_in(&self) -> bool {
        self.tokens.lock().unwrap().is_some()
    }

    pub fn logout(&self) {
        if let Some(t) = self.tokens.lock().unwrap().take() {
            let _ = self.raw("POST", "api/auth/logout", Some(&json!({ "refreshToken": t.refresh_token })), None);
        }
    }

    /// Süresi dolmak üzereyse yeniler. Yenileme anahtarı tek kullanımlıktır: kilit altında
    /// alınır ve kullanılmadan önce saklanır, yoksa sunucu bütün oturumları kapatır.
    pub fn access_token(&self, force: Option<&str>) -> Result<String> {
        let mut guard = self.tokens.lock().unwrap();
        let current = guard.clone().ok_or(Error::SignedOut)?;
        let stale = force == Some(current.access_token.as_str())
            || parse_ms(&current.access_expires_at) < now_ms() + 60_000;
        if !stale {
            return Ok(current.access_token);
        }
        let (status, body) = self.raw(
            "POST",
            "api/auth/refresh",
            Some(&json!({ "refreshToken": current.refresh_token })),
            None,
        )?;
        if status == 401 {
            *guard = None;
            self.store.remove(TOKENS)?;
            return Err(Error::SignedOut);
        }
        let fresh: Tokens = decode(check(status, body)?)?;
        self.store.put(TOKENS, &fresh)?;
        let token = fresh.access_token.clone();
        *guard = Some(fresh);
        Ok(token)
    }

    pub fn call<T: DeserializeOwned>(&self, method: &str, path: &str, body: Option<Value>) -> Result<T> {
        decode(self.send(method, path, body)?)
    }

    pub fn send(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
        let token = self.access_token(None)?;
        let (status, reply) = self.raw(method, path, body.as_ref(), Some(&token))?;
        if status != 401 {
            return check(status, reply);
        }
        let token = self.access_token(Some(&token))?;
        let (status, reply) = self.raw(method, path, body.as_ref(), Some(&token))?;
        check(status, reply)
    }

    fn raw(&self, method: &str, path: &str, body: Option<&Value>, token: Option<&str>) -> Result<(u16, Value)> {
        let mut request = ureq::http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.base))
            .header("X-App-Version", VERSION)
            .header("X-App-Platform", if cfg!(target_os = "ios") { "ios" } else { "desktop" });
        if let Some(token) = token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        if let Some(device) = self.device_id.lock().unwrap().as_deref() {
            request = request.header("X-Device-Id", device);
        }
        let result = match body {
            Some(body) => request
                .header("Content-Type", "application/json")
                .body(body.to_string())
                .map_err(|_| Error::Network)
                .and_then(|r| self.agent.run(r).map_err(|_| Error::Network)),
            None => request
                .body(())
                .map_err(|_| Error::Network)
                .and_then(|r| self.agent.run(r).map_err(|_| Error::Network)),
        };
        let mut response = result?;
        let status = response.status().as_u16();
        let text = response.body_mut().read_to_string().map_err(|_| Error::Network)?;
        Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
    }
}

fn check(status: u16, body: Value) -> Result<Value> {
    match status {
        200..=299 => Ok(body),
        426 => Err(Error::UpgradeRequired),
        401 if body["error"].is_null() => Err(Error::SignedOut),
        502..=504 => Err(Error::Network),
        _ => Err(Error::Refused(status, body["error"].as_str().unwrap_or_default().to_owned())),
    }
}

fn decode<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|_| Error::Refused(200, "unexpected_reply".into()))
}

pub fn parse_ms(text: &str) -> i64 {
    use time::format_description::well_known::Rfc3339;
    time::OffsetDateTime::parse(text, &Rfc3339)
        .map(|t| (t.unix_timestamp_nanos() / 1_000_000) as i64)
        .unwrap_or(0)
}

pub fn now_ms() -> i64 {
    (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
}
