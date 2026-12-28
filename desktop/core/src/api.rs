//! Sunucu uç noktaları ve oturum yenileme.

use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use ureq::tls::{Certificate, RootCerts, TlsConfig};

use crate::store::Store;
use crate::{Error, Result};

/// iPhone derlemesi kendi sürümünü verir; sunucu en düşük sürümü uygulamanınkiyle karşılaştırır.
const VERSION: &str = match option_env!("MIMIR_APP_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
const PLATFORM: &str = if cfg!(target_os = "ios") { "ios" } else { "desktop" };
const TOKENS: &str = "tokens";
const REMOVED: &str = "deviceRemoved";
/// Yavaş bağlantıda 2 MB'lık fotoğraf 20 saniyeye sığmaz.
const TRANSFER: Duration = Duration::from_secs(150);
/// En büyük boyda 100 mesajlık bir sayfa (kaçış karakterleriyle) sığmalı; sığmazsa eşitleme kilitlenir.
const MAX_REPLY: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionView {
    pub current: String,
    pub latest: String,
    /// Sunucu bu sürümü artık kabul etmiyor.
    pub required: bool,
}

fn older(a: &str, b: &str) -> bool {
    let parts = |v: &str| {
        let mut n = v.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        [(); 3].map(|_| n.next().unwrap_or(0))
    };
    parts(a) < parts(b)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub access_token: String,
    pub access_expires_at: String,
    pub refresh_token: String,
}

/// Paketlenmiş uygulama yayından önce bu bilgisayardaki şifreli bir sunucuya karşı denenir.
/// Başka hiçbir adres için ek sertifikaya güvenilmez.
pub(crate) fn test_root(base: &str) -> Option<Vec<u8>> {
    let local = base.starts_with("https://localhost:");
    std::fs::read(local.then(|| std::env::var_os("MIMIR_TEST_ROOT")).flatten()?).ok()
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
        let mut tls = TlsConfig::builder();
        if let Some(root) = test_root(&base) {
            let root = Certificate::from_pem(&root).map_err(|_| Error::Network)?;
            tls = tls.root_certs(RootCerts::new_with_certs(&[root]));
        }
        let agent = ureq::Agent::config_builder()
            .tls_config(tls.build())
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

    pub fn register(&self, invite: &str, email: &str, username: &str, password: &str) -> Result<()> {
        let body = json!({ "invitationToken": invite, "email": email, "username": username, "password": password });
        let (status, reply) = self.raw("POST", "api/auth/register", Some(&body), None)?;
        check(status, reply).map(|_| ())
    }

    pub fn forgot_password(&self, account: &str) -> Result<()> {
        let (status, reply) = self.raw("POST", "api/auth/forgot-password", Some(&json!({ "usernameOrEmail": account })), None)?;
        check(status, reply).map(|_| ())
    }

    /// Hesabın yeni durumunu döndürür (`Active`, `PendingAdmin`).
    pub fn reset_password(&self, account: &str, code: &str, new: &str) -> Result<String> {
        let body = json!({ "usernameOrEmail": account, "code": code, "newPassword": new });
        let (status, reply) = self.raw("POST", "api/auth/reset-password", Some(&body), None)?;
        Ok(check(status, reply)?["status"].as_str().unwrap_or_default().to_owned())
    }

    /// Giriş gerektirmez; eski sürüm daha giriş ekranında durdurulur.
    pub fn version(&self) -> Result<VersionView> {
        let (status, reply) = self.raw("GET", &format!("api/app/version?platform={PLATFORM}"), None, None)?;
        let reply = check(status, reply)?;
        let text = |name: &str| reply[name].as_str().unwrap_or("0.0.0").to_owned();
        Ok(VersionView {
            current: VERSION.to_owned(),
            latest: text("latestVersion"),
            required: older(VERSION, &text("minSupportedVersion")),
        })
    }

    pub fn signed_in(&self) -> bool {
        self.tokens.lock().unwrap().is_some()
    }

    /// Uygulama kapanıp açılsa da kaldırıldığını söyler; yerel kayıt silinene dek sürer.
    pub fn device_removed(&self) -> Result<bool> {
        Ok(self.store.get(REMOVED)?.unwrap_or(false))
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
            if removed(&body) {
                self.store.put(REMOVED, &true)?;
                return Err(Error::DeviceRemoved);
            }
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
        if status == 410 && removed(&reply) {
            self.store.remove(TOKENS)?;
            self.store.put(REMOVED, &true)?;
            *self.tokens.lock().unwrap() = None;
            return Err(Error::DeviceRemoved);
        }
        if status != 401 {
            return check(status, reply);
        }
        let token = self.access_token(Some(&token))?;
        let (status, reply) = self.raw(method, path, body.as_ref(), Some(&token))?;
        check(status, reply)
    }

    /// Ham baytları yükler; yanıt JSON'dur.
    pub fn upload(&self, path: &str, body: &[u8]) -> Result<Value> {
        let (status, reply) = self.transfer(|token| {
            self.request("POST", path, Some(token))
                .header("Content-Type", "application/octet-stream")
                .body(body)
                .map_err(|_| Error::Network)
                .and_then(|r| {
                    let r = self.agent.configure_request(r).timeout_global(Some(TRANSFER)).build();
                    self.agent.run(r).map_err(|_| Error::Network)
                })
        }, MAX_REPLY)?;
        check(status, serde_json::from_slice(&reply).unwrap_or(Value::Null))
    }

    /// Ham baytları indirir. Sınırı aşan yanıt kesilir; çağıran uzunluktan anlar.
    pub fn download(&self, path: &str, limit: u64) -> Result<Vec<u8>> {
        let (status, reply) = self.transfer(|token| {
            self.request("GET", path, Some(token)).body(()).map_err(|_| Error::Network).and_then(|r| {
                let r = self.agent.configure_request(r).timeout_global(Some(TRANSFER)).build();
                self.agent.run(r).map_err(|_| Error::Network)
            })
        }, limit + 1)?;
        if (200..300).contains(&status) {
            return Ok(reply);
        }
        check(status, serde_json::from_slice(&reply).unwrap_or(Value::Null)).map(|_| Vec::new())
    }

    fn transfer(
        &self,
        run: impl Fn(&str) -> Result<ureq::http::Response<ureq::Body>>,
        limit: u64,
    ) -> Result<(u16, Vec<u8>)> {
        let token = self.access_token(None)?;
        let mut response = run(&token)?;
        if response.status().as_u16() == 401 {
            response = run(&self.access_token(Some(&token))?)?;
        }
        let mut bytes = Vec::new();
        let status = response.status().as_u16();
        response.body_mut().as_reader().take(limit).read_to_end(&mut bytes).map_err(|_| Error::Network)?;
        Ok((status, bytes))
    }

    fn request(&self, method: &str, path: &str, token: Option<&str>) -> ureq::http::request::Builder {
        let mut request = ureq::http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.base))
            .header("X-App-Version", VERSION)
            .header("X-App-Platform", PLATFORM);
        if let Some(token) = token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        if let Some(device) = self.device_id.lock().unwrap().as_deref() {
            request = request.header("X-Device-Id", device);
        }
        request
    }

    fn raw(&self, method: &str, path: &str, body: Option<&Value>, token: Option<&str>) -> Result<(u16, Value)> {
        let request = self.request(method, path, token);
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
        let text = response.body_mut().with_config().limit(MAX_REPLY).read_to_string().map_err(|_| Error::Network)?;
        Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
    }
}

fn removed(body: &Value) -> bool {
    body["error"] == "device_removed"
}

fn check(status: u16, body: Value) -> Result<Value> {
    match status {
        200..=299 => Ok(body),
        426 => Err(Error::UpgradeRequired),
        401 if removed(&body) => Err(Error::DeviceRemoved),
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

#[cfg(test)]
mod tests {
    use super::older;

    #[test]
    fn surum_sayi_olarak_karsilastirilir() {
        assert!(older("0.9.0", "0.10.0"));
        assert!(older("1.4", "1.4.1"));
        assert!(!older("0.1.0", "0.1.0"));
        assert!(!older("1.0.0", "0.9.9"));
    }
}
