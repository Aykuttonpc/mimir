//! Motorun sunucudan istedikleri. Çağrılar bekletir; ağ `mimir-client` içindedir.

use std::sync::Arc;

use mimir_client::{Client, Error, Result};
use mimir_crypto::call::{Participant, SendOutcome};
use serde_json::Value;

pub enum BeatReply {
    Ok(Vec<Participant>),
    /// Kira yenilendi ama kamera ya da ekran yeri yok.
    Refused(String),
    Gone,
    Failed,
}

pub trait Server: Send + Sync + 'static {
    fn turn(&self) -> Result<Value>;
    fn join(&self, session: &str) -> Result<Vec<Participant>>;
    fn beat(&self, session: &str, muted: bool, camera: bool, screen: bool) -> BeatReply;
    fn leave(&self, session: &str);
    fn send(&self, session: &str, to_user: &str, to_session: &str, body: &Value) -> SendOutcome;
}

pub fn participants(state: &Value) -> Vec<Participant> {
    serde_json::from_value(state["participants"].clone()).unwrap_or_default()
}

pub struct Group {
    pub client: Arc<Client>,
    pub conversation: String,
}

impl Server for Group {
    fn turn(&self) -> Result<Value> {
        self.client.turn_credentials()
    }

    fn join(&self, session: &str) -> Result<Vec<Participant>> {
        self.client.join_call(&self.conversation, session).map(|state| participants(&state))
    }

    fn beat(&self, session: &str, muted: bool, camera: bool, screen: bool) -> BeatReply {
        match self.client.beat_call(&self.conversation, session, muted, camera, screen) {
            Ok(state) => BeatReply::Ok(participants(&state)),
            Err(Error::Refused(404, code)) if code == "replaced" || code == "ended" => BeatReply::Refused(code),
            Err(Error::Refused(404, _)) => BeatReply::Gone,
            Err(Error::Refused(409, code)) => BeatReply::Refused(code),
            Err(_) => BeatReply::Failed,
        }
    }

    fn leave(&self, session: &str) {
        // Ulaşılamazsa sunucu kirası dolunca kendisi çıkarır.
        let _ = self.client.leave_call(&self.conversation, session);
    }

    fn send(&self, session: &str, to_user: &str, to_session: &str, body: &Value) -> SendOutcome {
        match self.client.signal_call(&self.conversation, session, to_user, to_session, body) {
            Ok(()) => SendOutcome::Sent,
            Err(Error::NeedsApproval) => SendOutcome::NeedsApproval,
            Err(_) => SendOutcome::Failed,
        }
    }
}
