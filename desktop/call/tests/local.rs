//! Gerçek aygıt yolu, sanal aygıtlarla: yalnızca CI'daki boş PulseAudio ve Xvfb üzerinde çalışır.
//! Kullanıcının bilgisayarında mikrofonu, hoparlörü ve ekranı açacağı için elle çalıştırılmaz.
#![cfg(target_os = "linux")]

mod common;

use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use common::{link, seen, session, until, Synthetic};
use mimir_call::local::Local;
use mimir_call::media::{Choice, Devices};
use mimir_call::server::{BeatReply, Server};
use mimir_call::{Engine, Kind};
use mimir_client::background::Update;
use mimir_client::Result;
use mimir_crypto::call::{Participant, SendOutcome};
use serde_json::{json, Value};

const SOON: Duration = Duration::from_secs(20);

type Inside = Arc<Mutex<Vec<(Participant, Weak<Engine>)>>>;

/// İki kişilik en yalın oda; kuralları loopback ve server sınamaları denetler.
struct Desk {
    inside: Inside,
    user: &'static str,
    engine: Mutex<Weak<Engine>>,
}

impl Desk {
    fn list(&self) -> Vec<Participant> {
        self.inside
            .lock()
            .unwrap()
            .iter()
            .map(|(p, _)| p.clone())
            .collect()
    }

    fn tell(&self, user: Option<&str>, update: Update) {
        let all: Vec<_> = self
            .inside
            .lock()
            .unwrap()
            .iter()
            .map(|(p, e)| (p.user_id.clone(), e.clone()))
            .collect();
        for engine in all
            .iter()
            .filter(|(u, _)| user.is_none_or(|to| to == u))
            .filter_map(|(_, e)| e.upgrade())
        {
            engine.on_update(&update);
        }
    }

    fn announce(&self) -> Vec<Participant> {
        let list = self.list();
        self.tell(
            None,
            Update::Call {
                state: json!({ "conversationId": "oda", "participants": list }),
            },
        );
        list
    }
}

impl Server for Desk {
    fn turn(&self) -> Result<Value> {
        Ok(json!({ "urls": [] }))
    }

    fn join(&self, session: &str) -> Result<Vec<Participant>> {
        let participant =
            serde_json::from_value(json!({ "userId": self.user, "sessionId": session })).unwrap();
        self.inside
            .lock()
            .unwrap()
            .push((participant, self.engine.lock().unwrap().clone()));
        Ok(self.announce())
    }

    fn beat(&self, session: &str, muted: bool, camera: bool, screen: bool) -> BeatReply {
        for (p, _) in self
            .inside
            .lock()
            .unwrap()
            .iter_mut()
            .filter(|(p, _)| p.session_id == session)
        {
            (p.muted, p.camera, p.screen) = (muted, camera, screen);
        }
        BeatReply::Ok(self.announce())
    }

    fn leave(&self, session: &str) {
        self.inside
            .lock()
            .unwrap()
            .retain(|(p, _)| p.session_id != session);
    }

    fn send(&self, session: &str, to_user: &str, _: &str, body: &Value) -> SendOutcome {
        let signal = json!({ "conversationId": "oda", "fromUserId": self.user, "fromSession": session, "signal": body });
        self.tell(Some(to_user), Update::Signal { signal });
        SendOutcome::Sent
    }
}

fn enter(inside: &Inside, user: &'static str, devices: Arc<dyn Devices>) -> Arc<Engine> {
    let engine = Arc::new(Engine::new(devices, |_| {}).unwrap());
    let desk = Desk {
        inside: inside.clone(),
        user,
        engine: Mutex::new(Arc::downgrade(&engine)),
    };
    engine.join(Arc::new(desk), "oda", false).unwrap();
    engine
}

/// Kayıt sırasında hoparlörden çıkan en yüksek örnek.
fn loudness(source: &str) -> i32 {
    let out = std::process::Command::new("timeout")
        .args([
            "2",
            "parec",
            "--raw",
            "--format=s16le",
            "--rate=48000",
            "--channels=1",
            "-d",
            source,
        ])
        .output()
        .unwrap();
    out.stdout
        .chunks_exact(2)
        .map(|b| i32::from(i16::from_le_bytes([b[0], b[1]])).abs())
        .max()
        .unwrap_or(0)
}

#[test]
#[ignore = "sanal ses sunucusu ve sanal ekran ister"]
fn sanal_mikrofon_hoparlor_ve_ekran() {
    assert!(
        std::env::var_os("MIMIR_SANAL_AYGIT").is_some(),
        "gerçek aygıtlarda çalıştırılmaz"
    );
    let local = Arc::new(Local::default());
    let list = local.list();
    println!("{list:?}");
    let find = |devices: &[mimir_call::media::Device], name: &str| {
        devices
            .iter()
            .find(|d| d.name.contains(name) && !d.name.starts_with("default"))
            .map(|d| d.id.clone())
    };
    let microphone = find(&list.microphones, "sanal_mikrofon").expect("sanal mikrofon listede yok");
    let speaker = find(&list.speakers, "sanal_hoparlor").expect("sanal hoparlör listede yok");
    assert!(
        local.choose(Choice::Microphone, Some(microphone))
            && local.choose(Choice::Speaker, Some(speaker))
    );

    let inside = Inside::default();
    let own = enter(&inside, "a", local.clone());
    let other = enter(&inside, "b", Arc::new(Synthetic::new(90)));
    until("bağlantı", SOON, || {
        (own.report().len() == 1 && other.report().len() == 1).then_some(())
    });
    assert!(own.state()["notice"].is_null(), "çalışan ses aygıtı için uyarı: {}", own.state());
    let id = session(&own);
    until("mikrofonun sesi", SOON, || {
        link(&other, &id).filter(|r| r.audio_energy > 0.001)
    });
    assert!(
        loudness("sanal_hoparlor.monitor") > 1000,
        "gelen ses hoparlöre ulaşmadı"
    );

    // Arama sürerken aygıt değiştirme sesi kesmemeli.
    assert!(local.choose(Choice::Microphone, None) && local.choose(Choice::Speaker, None));
    let before = link(&other, &id).unwrap().audio_energy;
    until("aygıt değişti", SOON, || {
        link(&other, &id).filter(|r| r.audio_energy > before + 0.001)
    });

    let list = local.sources();
    println!("{list:?}");
    assert!(!list.system);
    let screen = list
        .sources
        .iter()
        .find(|s| s.kind == "screen")
        .expect("ekran listede yok")
        .id
        .clone();
    own.share_screen(Some(screen), true);
    let (width, height, _) = until("ekran görüntüsü", SOON, || {
        seen(&other, &id, Kind::Screen)
    });
    assert_eq!((width, height), (1280, 720));
    // Sanal mikrofonu besleyen `pacat` başka bir programdır; çaldığı ton paylaşımla gitmeli.
    until("bilgisayarın sesi", SOON, || {
        link(&other, &id).filter(|r| r.sound_energy > 0.001)
    });
    assert_eq!(own.state()["sound"], true);

    own.leave();
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        loudness("sanal_hoparlor.monitor") < 10,
        "ayrıldıktan sonra hoparlör çalıyor"
    );
}
