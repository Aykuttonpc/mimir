//! Bağlantıyı açık tutan döngü: kaydolur, kuyruğu çeker, sunucunun haberini dinler.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;

use crate::realtime::{listen, Event};
use crate::{Client, Error};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Update {
    Online,
    Offline { message: String },
    /// Sunucu bu sürümü kabul etmiyor; arayüz güncelleme ekranını gösterir.
    UpgradeRequired,
    SignedOut,
    /// Yerel kayıt değişti; arayüz listeyi yeniden okur.
    Changed { received: u32, blocked: Vec<String> },
    Friends,
}

const IDLE: Duration = Duration::from_secs(1);
const MAX_WAIT: u32 = 30;

/// `stop` true olana kadar döner; kendi iş parçacığında çalıştırılmalı.
pub fn run(client: &Client, stop: &AtomicBool, on_update: impl Fn(Update)) {
    let mut wait = 1;
    let mut was_signed_in = false;
    while !stop.load(Ordering::Relaxed) {
        if !client.signed_in() {
            if std::mem::take(&mut was_signed_in) {
                on_update(Update::SignedOut);
            }
            std::thread::sleep(IDLE);
            continue;
        }
        was_signed_in = true;
        let mut connected = false;
        let result = session(client, stop, &on_update, &mut connected);
        if !client.signed_in() || stop.load(Ordering::Relaxed) {
            continue;
        }
        match result {
            Ok(()) => {}
            Err(Error::UpgradeRequired) => on_update(Update::UpgradeRequired),
            Err(e) => on_update(Update::Offline { message: e.to_string() }),
        }
        if connected {
            wait = 1;
        }
        for _ in 0..wait {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(IDLE);
        }
        wait = (wait * 2).min(MAX_WAIT);
    }
}

fn session(client: &Client, stop: &AtomicBool, on_update: &impl Fn(Update), connected: &mut bool) -> Result<(), Error> {
    client.start()?;
    client.refresh_conversations()?;
    let token = client.access_token()?;
    let user = client.me().map(|m| m.id);
    let mut failure = None;
    let outcome = listen(client.base(), &token, |event| {
        // Bu arada çıkıp başka hesapla girilmişse bağlantı eskisine aittir.
        if stop.load(Ordering::Relaxed) || !client.signed_in() || client.me().map(|m| m.id) != user {
            return false;
        }
        let step = match event {
            // Bağlanmadan önce gelenler için de bir kez çekilir; arada boşluk kalmaz.
            Event::Connected => {
                *connected = true;
                on_update(Update::Online);
                pull(client, on_update)
            }
            Event::Idle => Ok(()),
            Event::Server(name, _) => match name.as_str() {
                "MessageReceived" | "MessageEdited" | "MessageDeleted" => pull(client, on_update),
                "ConversationMemberAdded" | "ConversationMemberRemoved" | "ConversationRenamed" | "ConversationRead" => {
                    client.refresh_conversations().map(|_| on_update(Update::Changed { received: 0, blocked: vec![] }))
                }
                "PresenceChanged" => {
                    on_update(Update::Friends);
                    Ok(())
                }
                _ => Ok(()),
            },
        };
        match step {
            Ok(()) => true,
            Err(e) => {
                failure = Some(e);
                false
            }
        }
    });
    failure.map_or(outcome, Err)
}

fn pull(client: &Client, on_update: &impl Fn(Update)) -> Result<(), Error> {
    let result = client.sync()?;
    on_update(Update::Changed { received: result.received, blocked: result.blocked });
    Ok(())
}
