//! Sunucunun yerine geçen bellekteki oda: katılanları tutar, sinyali taşır.

use std::sync::{Arc, Mutex, Weak};

use mimir_client::background::Update;
use mimir_client::{Error, Result};
use mimir_crypto::call::{Participant, SendOutcome};
use serde_json::{json, Value};

use crate::engine::Engine;
use crate::net::{relay_secret, RELAY_USER};
use crate::server::{participants, BeatReply, Server};

pub const ROOM: &str = "oda";

#[derive(Default)]
pub struct Hall {
    inside: Mutex<Vec<Participant>>,
    pub engines: Mutex<Vec<(String, Weak<Engine>)>>,
}

impl Hall {
    fn state(&self) -> Value {
        json!({ "conversationId": ROOM, "participants": *self.inside.lock().unwrap() })
    }

    fn each(&self, mut run: impl FnMut(&str, &Engine)) {
        let engines: Vec<_> = self.engines.lock().unwrap().clone();
        for (user, engine) in engines {
            if let Some(engine) = engine.upgrade() {
                run(&user, &engine);
            }
        }
    }

    fn announce(&self) {
        let update = Update::Call { state: self.state() };
        self.each(|_, engine| engine.on_update(&update));
    }
}

pub struct Door {
    pub hall: Arc<Hall>,
    pub user: String,
    pub relay: Option<String>,
}

impl Server for Door {
    fn turn(&self) -> Result<Value> {
        Ok(match &self.relay {
            None => json!({ "urls": [], "username": "", "credential": "" }),
            Some(host) => json!({
                "urls": [format!("turn:{host}:3478?transport=udp"), format!("turn:{host}:3478?transport=tcp")],
                "username": RELAY_USER, "credential": relay_secret(),
            }),
        })
    }

    fn join(&self, session: &str) -> Result<Vec<Participant>> {
        let mut inside = self.hall.inside.lock().unwrap();
        if inside.len() >= 8 {
            return Err(Error::Refused(409, "call_full".into()));
        }
        inside.push(Participant {
            user_id: self.user.clone(),
            username: self.user.clone(),
            session_id: session.to_owned(),
            muted: false,
            camera: false,
            screen: false,
        });
        drop(inside);
        self.hall.announce();
        Ok(participants(&self.hall.state()))
    }

    fn beat(&self, session: &str, muted: bool, camera: bool, screen: bool) -> BeatReply {
        let mut inside = self.hall.inside.lock().unwrap();
        let Some(own) = inside.iter_mut().find(|p| p.session_id == session) else { return BeatReply::Gone };
        (own.muted, own.camera, own.screen) = (muted, camera, screen);
        drop(inside);
        self.hall.announce();
        BeatReply::Ok(participants(&self.hall.state()))
    }

    fn leave(&self, session: &str) {
        self.hall.inside.lock().unwrap().retain(|p| p.session_id != session);
        self.hall.announce();
    }

    fn send(&self, session: &str, to_user: &str, _: &str, body: &Value) -> SendOutcome {
        let signal = json!({ "conversationId": ROOM, "fromUserId": self.user, "fromSession": session, "signal": body });
        self.hall.each(|user, engine| {
            if user == to_user {
                engine.on_update(&Update::Signal { signal: signal.clone() });
            }
        });
        SendOutcome::Sent
    }
}
