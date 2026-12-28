//! Bağlantıyı açık tutan döngü: kaydolur, kuyruğu çeker, sunucunun haberini dinler.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::realtime::{talk, Event};
use crate::{Client, Error};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Update {
    Online,
    Offline { message: String },
    /// Sunucu bu sürümü kabul etmiyor; arayüz güncelleme ekranını gösterir.
    UpgradeRequired,
    SignedOut,
    /// Hesabın başka bir cihazı bunu kaldırdı; yerel kayıt durur, silmeyi kullanıcı seçer.
    DeviceRemoved,
    /// Hesabın cihazları değişti; arayüz onay bekleyen var mı diye yeniden sorar.
    Devices,
    /// Yerel kayıt değişti; arayüz listeyi yeniden okur.
    Changed { received: u32, blocked: Vec<String> },
    Friends,
    /// Biri açık sohbette yazıyor ya da durdu.
    #[serde(rename_all = "camelCase")]
    Typing { conversation_id: String, user_id: String, typing: bool },
    /// Ürettiğin QR ya da bağlantı kullanıldı. `friends`: arkadaş oldunuz; değilse istek onayını bekliyor.
    FriendCode { username: String, friends: bool },
    /// Pomodoro odası değişti; açık ekran durumu yeniden okur.
    #[serde(rename_all = "camelCase")]
    Room { conversation_id: String },
    /// Oda bildirimi. `held`: odak boyunca susturulan mesaj sayısı.
    #[serde(rename_all = "camelCase")]
    Notice { conversation_id: String, kind: String, title: String, text: String, held: u32 },
    Cheer { cheer: Value },
    /// Aramadakilerin güncel listesi.
    Call { state: Value },
    /// Bu hesabı şu anda çaldıran birebir aramaların tamamı; boşsa zil susar.
    Ringing { calls: Vec<Value> },
    /// Birebir arama yanıtlandı ya da kapandı. `reason`: answered, declined, missed, cancelled, ended.
    #[serde(rename_all = "camelCase")]
    Settled { conversation_id: String, reason: String },
    /// Çözülmüş bağlantı bilgisi.
    Signal { signal: Value },
}

const IDLE: Duration = Duration::from_secs(1);
const MAX_WAIT: u32 = 30;

/// `stop` true olana kadar döner; kendi iş parçacığında çalıştırılmalı.
pub fn run(client: &Client, stop: &AtomicBool, on_update: impl Fn(Update)) {
    std::thread::scope(|scope| {
        scope.spawn(|| photos(client, stop));
        messages(client, stop, on_update);
    });
}

/// Fotoğraf indirmek dinleyiciyi bekletmesin diye ayrı yürür; arama sinyalleri gecikmez.
fn photos(client: &Client, stop: &AtomicBool) {
    let mut wait = 1;
    while !stop.load(Ordering::Relaxed) {
        wait = if matches!(guarded(|| client.fetch_photos()), Some(Ok(_))) { 1 } else { (wait * 2).min(MAX_WAIT) };
        for _ in 0..wait {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(IDLE);
        }
    }
}

fn messages(client: &Client, stop: &AtomicBool, on_update: impl Fn(Update)) {
    let mut wait = 1;
    let mut was_signed_in = false;
    while !stop.load(Ordering::Relaxed) {
        if !client.signed_in() {
            if std::mem::take(&mut was_signed_in) {
                let removed = client.device_removed().unwrap_or(false);
                on_update(if removed { Update::DeviceRemoved } else { Update::SignedOut });
            }
            std::thread::sleep(IDLE);
            continue;
        }
        was_signed_in = true;
        let mut connected = false;
        let result = guarded(|| session(client, stop, &on_update, &mut connected));
        client.online.store(false, Ordering::Relaxed);
        if !client.signed_in() || stop.load(Ordering::Relaxed) {
            continue;
        }
        match result {
            Some(Ok(())) => {}
            Some(Err(Error::UpgradeRequired)) => on_update(Update::UpgradeRequired),
            Some(Err(e)) => on_update(Update::Offline { message: e.to_string() }),
            None => on_update(Update::Offline { message: "Beklenmeyen bir hata oldu.".to_owned() }),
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
    let outcome = talk(client.base(), &token, || client.outgoing(), |event| {
        // Bu arada çıkıp başka hesapla girilmişse bağlantı eskisine aittir.
        if stop.load(Ordering::Relaxed) || !client.signed_in() || client.me().map(|m| m.id) != user {
            return false;
        }
        let step = match event {
            // Bağlanmadan önce gelenler için de bir kez çekilir; arada boşluk kalmaz.
            Event::Connected => {
                *connected = true;
                // Kopukken yazılanın haberi bayattır.
                client.outgoing();
                client.online.store(true, Ordering::Relaxed);
                on_update(Update::Online);
                // Kopukken başlayan arama çalsın, biten sussun.
                if let Ok(calls) = client.ringing_calls() {
                    on_update(Update::Ringing { calls });
                }
                devices(client, on_update)
            }
            Event::Idle => Ok(()),
            Event::Server(name, value) => match name.as_str() {
                "MessageReceived" | "MessageEdited" | "MessageDeleted" | "GroupKeysChanged" => pull(client, on_update),
                "ConversationMemberAdded" | "ConversationMemberRemoved" | "ConversationRenamed" | "ConversationRead" => {
                    client.refresh_conversations().map(|_| on_update(Update::Changed { received: 0, blocked: vec![] }))
                }
                "DevicesChanged" => devices(client, on_update),
                "PresenceChanged" => {
                    on_update(Update::Friends);
                    Ok(())
                }
                "Typing" => {
                    on_update(Update::Typing {
                        conversation_id: text(&value, "conversationId"),
                        user_id: text(&value, "fromUserId"),
                        typing: value["isTyping"] == true,
                    });
                    Ok(())
                }
                "FriendCodeRedeemed" => {
                    on_update(Update::FriendCode { username: text(&value, "username"), friends: value["status"] == "Friends" });
                    on_update(Update::Friends);
                    Ok(())
                }
                "PomodoroChanged" => {
                    on_update(Update::Room { conversation_id: text(&value, "conversationId") });
                    Ok(())
                }
                "PomodoroCheer" => {
                    on_update(Update::Cheer { cheer: value });
                    Ok(())
                }
                "RoomNotice" => {
                    on_update(notice(client, &value));
                    Ok(())
                }
                "GroupCallChanged" => {
                    on_update(Update::Call { state: value });
                    Ok(())
                }
                "CallRinging" => {
                    let calls = client.ringing_calls().unwrap_or_else(|_| vec![value]);
                    on_update(Update::Ringing { calls });
                    Ok(())
                }
                "CallSettled" => {
                    on_update(Update::Settled { conversation_id: text(&value, "conversationId"), reason: text(&value, "reason") });
                    Ok(())
                }
                "GroupCallSignal" => {
                    // Çözülemeyen tek sinyal bağlantıyı düşürmesin; arayan yeniden dener.
                    if let Ok(Some(signal)) = client.open_signal(value) {
                        on_update(Update::Signal { signal });
                    }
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

/// Çöken iş `None` verir; döngü ölürse pencere açık kalır ama mesaj ve arama gelmez.
fn guarded<T>(work: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok()
}

fn text(value: &Value, field: &str) -> String {
    value[field].as_str().unwrap_or_default().to_owned()
}

fn notice(client: &Client, value: &Value) -> Update {
    let conversation_id = text(value, "conversationId");
    let kind = text(value, "kind");
    let held = match kind.as_str() {
        // Durum okununca odak süresi kadar sessizlik başlar.
        "focus" => {
            let _ = client.room(&conversation_id, "state", Value::Null);
            0
        }
        "plan" | "call" | "due" => 0,
        _ => client.take_held(&conversation_id),
    };
    Update::Notice { conversation_id, kind, title: text(value, "title"), text: text(value, "text"), held }
}

fn devices(client: &Client, on_update: &impl Fn(Update)) -> Result<(), Error> {
    client.refresh_own_devices()?;
    on_update(Update::Devices);
    pull(client, on_update)
}

fn pull(client: &Client, on_update: &impl Fn(Update)) -> Result<(), Error> {
    let result = client.sync()?;
    on_update(Update::Changed { received: result.received, blocked: result.blocked });
    Ok(())
}
