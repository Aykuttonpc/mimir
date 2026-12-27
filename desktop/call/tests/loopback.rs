//! Sunucusuz: aynı süreçteki motorlar gerçek WebRTC ile birbirine bağlanır, sinyali bellekteki oda taşır.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use common::{link, near, peers, seen, session, until, Synthetic};
use mimir_call::server::{participants, BeatReply, Server};
use mimir_call::{Engine, Kind, LinkReport};
use mimir_client::background::Update;
use mimir_client::{Error, Result};
use mimir_crypto::call::{Participant, SendOutcome, Showing};
use serde_json::{json, Value};

const ROOM: &str = "oda";
const SOON: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Hall {
    inside: Mutex<Vec<Participant>>,
    engines: Mutex<Vec<(String, Weak<Engine>)>>,
    /// Kötü niyetli sunucu: teklif ve yanıtlardaki parmak izini değiştirir.
    tamper: AtomicBool,
}

impl Hall {
    fn state(&self) -> Value {
        json!({ "conversationId": ROOM, "participants": *self.inside.lock().unwrap() })
    }

    fn announce(&self) {
        let update = Update::Call { state: self.state() };
        self.each(|_, engine| engine.on_update(&update));
    }

    fn each(&self, mut run: impl FnMut(&str, &Engine)) {
        let engines: Vec<_> = self.engines.lock().unwrap().clone();
        for (user, engine) in engines {
            if let Some(engine) = engine.upgrade() {
                run(&user, &engine);
            }
        }
    }

    fn kick(&self, session: &str) {
        self.inside.lock().unwrap().retain(|p| p.session_id != session);
        self.announce();
    }
}

struct Door {
    hall: Arc<Hall>,
    user: String,
}

impl Server for Door {
    fn turn(&self) -> Result<Value> {
        Ok(json!({ "urls": [], "username": "", "credential": "" }))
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
        let taken = |inside: &[Participant], on: fn(&Participant) -> bool| {
            inside.iter().filter(|p| p.session_id != session && on(p)).count()
        };
        let (cameras, screens) = (taken(&inside, |p| p.camera), taken(&inside, |p| p.screen));
        let Some(own) = inside.iter_mut().find(|p| p.session_id == session) else { return BeatReply::Gone };
        if camera && cameras >= 4 {
            return BeatReply::Refused("camera_full".into());
        }
        if screen && screens >= 1 {
            return BeatReply::Refused("screen_busy".into());
        }
        (own.muted, own.camera, own.screen) = (muted, camera, screen);
        drop(inside);
        self.hall.announce();
        BeatReply::Ok(participants(&self.hall.state()))
    }

    fn leave(&self, session: &str) {
        self.hall.kick(session);
    }

    fn send(&self, session: &str, to_user: &str, _: &str, body: &Value) -> SendOutcome {
        let mut body = body.clone();
        if self.hall.tamper.load(Ordering::Acquire) {
            if let Some(sdp) = body["sdp"].as_str() {
                let forged = sdp.lines().map(|line| match line.strip_prefix("a=fingerprint:sha-256 ") {
                    Some(print) => format!("a=fingerprint:sha-256 {}", print.chars().rev().collect::<String>()),
                    None => line.to_owned(),
                });
                body["sdp"] = json!(forged.collect::<Vec<_>>().join("\r\n") + "\r\n");
            }
        }
        let signal = json!({ "conversationId": ROOM, "fromUserId": self.user, "fromSession": session, "signal": body });
        self.hall.each(|user, engine| {
            if user == to_user {
                engine.on_update(&Update::Signal { signal: signal.clone() });
            }
        });
        SendOutcome::Sent
    }
}

struct Person {
    engine: Arc<Engine>,
    door: Arc<Door>,
    devices: Arc<Synthetic>,
}

fn person(hall: &Arc<Hall>, name: &str, devices: Synthetic) -> Person {
    let devices = Arc::new(devices);
    let engine = Arc::new(Engine::new(devices.clone(), |_| {}).unwrap());
    hall.engines.lock().unwrap().push((name.to_owned(), Arc::downgrade(&engine)));
    Person { engine, door: Arc::new(Door { hall: hall.clone(), user: name.to_owned() }), devices }
}

impl Person {
    fn join(&self) {
        self.engine.join(self.door.clone(), ROOM, false).unwrap();
    }
}

fn connected(engine: &Engine, count: usize) -> Option<()> {
    (engine.report().len() == count).then_some(())
}

/// Ölçülen ses enerjisi büyüyorsa ses gerçekten çözülüp çalınıyordur.
fn hears(engine: &Engine, from: &str, for_: Duration) -> f64 {
    grows(engine, from, for_, |r| r.audio_energy)
}

fn hears_screen(engine: &Engine, from: &str, for_: Duration) -> f64 {
    grows(engine, from, for_, |r| r.sound_energy)
}

fn grows(engine: &Engine, from: &str, for_: Duration, energy: fn(LinkReport) -> f64) -> f64 {
    let energy = || link(engine, from).map_or(0.0, energy);
    let before = energy();
    std::thread::sleep(for_);
    energy() - before
}

#[test]
fn ses_kamera_ve_ekran_iki_kisi_arasinda_gider() {
    let hall = Arc::new(Hall::default());
    let (a, b) = (person(&hall, "a", Synthetic::new(60)), person(&hall, "b", Synthetic::new(180)));
    a.join();
    b.join();
    until("bağlantı", SOON, || connected(&a.engine, 1).and(connected(&b.engine, 1)));
    let (sa, sb) = (session(&a.engine), session(&b.engine));

    assert!(hears(&a.engine, &sb, Duration::from_secs(2)) > 0.01, "b'nin sesi a'ya ulaşmadı");
    assert!(hears(&b.engine, &sa, Duration::from_secs(1)) > 0.005);
    until("konuşuyor işareti", SOON, || peers(&a.engine)[0]["speaking"].as_bool().filter(|s| *s));

    b.engine.set_muted(true);
    until("susturma duyuruldu", SOON, || peers(&a.engine)[0]["muted"].as_bool().filter(|m| *m));
    std::thread::sleep(Duration::from_millis(500));
    assert!(hears(&a.engine, &sb, Duration::from_secs(1)) < 0.0001, "susturulan ses hâlâ gidiyor");
    b.engine.set_muted(false);
    until("ses geri geldi", SOON, || (hears(&a.engine, &sb, Duration::from_millis(300)) > 0.001).then_some(()));

    a.engine.set_camera(true, None);
    let (w, h, shade) = until("a'nın kamerası b'de", SOON, || seen(&b.engine, &sa, Kind::Camera));
    assert!(near(shade, 60), "başkasının görüntüsü: {shade}");
    assert_eq!((w * 9, h > 0), (h * 16, true), "oran bozuldu: {w}x{h}");
    assert!(seen(&a.engine, mimir_call::SELF, Kind::Camera).is_some(), "kendi önizlemesi yok");

    b.engine.share_screen(None, true);
    let (_, _, shade) = until("b'nin ekranı a'da", SOON, || seen(&a.engine, &sb, Kind::Screen));
    assert!(near(shade, 180));

    a.engine.set_camera(false, None);
    until("kamera kapandı", SOON, || (a.devices.cameras.load(Ordering::Acquire) == 0).then_some(()));
    until("son kare silindi", SOON, || seen(&b.engine, &sa, Kind::Camera).is_none().then_some(()));
    b.engine.stop_screen();
    until("ekran kapandı", SOON, || (b.devices.screens.load(Ordering::Acquire) == 0).then_some(()));

    // Yeniden açılınca eski kare görünmemeli. Kapatıp hemen açınca yolda kalan son kare görülebilir.
    std::thread::sleep(Duration::from_millis(1500));
    a.devices.shade.store(100, Ordering::Release);
    b.devices.shade.store(220, Ordering::Release);
    a.engine.set_camera(true, None);
    b.engine.share_screen(None, true);
    let (_, _, shade) = until("kamera yeniden açıldı", SOON, || seen(&b.engine, &sa, Kind::Camera));
    assert!(near(shade, 100), "eski kamera karesi: {shade}");
    let (_, _, shade) = until("ekran yeniden açıldı", SOON, || seen(&a.engine, &sb, Kind::Screen));
    assert!(near(shade, 220), "eski ekran karesi: {shade}");

    a.engine.leave();
    assert_eq!(a.devices.cameras.load(Ordering::Acquire), 0, "ayrıldıktan sonra kamera açık");
    assert_eq!(a.devices.microphones.load(Ordering::Acquire), 0, "ayrıldıktan sonra mikrofon açık");
    assert!(a.engine.state().is_null());
    until("b tek kaldı", SOON, || peers(&b.engine).is_empty().then_some(()));
}

#[test]
fn one_cikan_kisi_buyuk_digerleri_kucuk_goruntu_ister() {
    let hall = Arc::new(Hall::default());
    let people: Vec<_> =
        (0..3).map(|i| person(&hall, &format!("k{i}"), Synthetic::new(40 + i * 60))).collect();
    people.iter().for_each(Person::join);
    until("üçlü ağ", SOON, || people.iter().all(|p| p.engine.report().len() == 2).then_some(()));
    let ids: Vec<_> = people.iter().map(|p| session(&p.engine)).collect();
    people[1].engine.set_camera(true, None);
    people[2].engine.set_camera(true, None);
    people[0].engine.set_showing(Showing::Full, Some(ids[1].clone()));

    let width = |of: usize| link(&people[0].engine, &ids[of]).map_or(0, |r| r.camera_width);
    until("öne çıkan 720p", Duration::from_secs(40), || (width(1) == 1280).then_some(()));
    until("diğeri küçük", SOON, || (width(2) == 320).then_some(()));

    people[0].engine.set_showing(Showing::Hidden, None);
    let frames = |of: usize| link(&people[0].engine, &ids[of]).map_or(0, |r| r.camera_frames);
    std::thread::sleep(Duration::from_secs(1));
    let before = (frames(1), frames(2));
    std::thread::sleep(Duration::from_secs(2));
    assert!(frames(1) - before.0 <= 2 && frames(2) - before.1 <= 2, "gizli pencereye görüntü geliyor");
}

#[test]
fn kucuk_goruntu_donmadan_ve_tam_hizda_akar() {
    let hall = Arc::new(Hall::default());
    let people: Vec<_> =
        (0..3).map(|i| person(&hall, &format!("h{i}"), Synthetic::new(40 + i * 60))).collect();
    people.iter().for_each(Person::join);
    until("üçlü ağ", SOON, || people.iter().all(|p| p.engine.report().len() == 2).then_some(()));
    let ids: Vec<_> = people.iter().map(|p| session(&p.engine)).collect();
    people[1].engine.set_camera(true, None);
    people[2].engine.set_camera(true, None);
    people[0].engine.set_showing(Showing::Full, Some(ids[1].clone()));
    let small = || link(&people[0].engine, &ids[2]).map_or((0, 0), |r| (r.camera_width, r.camera_frames));
    until("küçük görüntü", SOON, || (small().0 == 320).then_some(()));
    std::thread::sleep(Duration::from_secs(2));
    let speeds: Vec<_> = (0..4)
        .map(|_| {
            let before = small().1;
            std::thread::sleep(Duration::from_secs(2));
            small().1 - before
        })
        .collect();
    // Hedef 30; yüklü sınama makinesine pay bırakılır.
    assert!(speeds.iter().all(|&frames| frames >= 24), "2 saniyelik kare sayıları: {speeds:?}");
}

#[test]
fn iki_kisilik_kamera_akici_kalir() {
    let hall = Arc::new(Hall::default());
    let people = ["p", "r"].map(|name| person(&hall, name, Synthetic { grainy: true, ..Synthetic::new(90) }));
    people.iter().for_each(Person::join);
    until("bağlantı", SOON, || people.iter().all(|p| p.engine.report().len() == 1).then_some(()));
    let ids = [session(&people[0].engine), session(&people[1].engine)];
    people.iter().for_each(|p| p.engine.set_camera(true, None));
    let frames = |i: usize| link(&people[i].engine, &ids[1 - i]).map_or(0, |r| r.camera_frames);
    until("ilk kareler", SOON, || (frames(0) > 5 && frames(1) > 5).then_some(()));
    std::thread::sleep(Duration::from_secs(4));
    let before = [frames(0), frames(1)];
    std::thread::sleep(Duration::from_secs(5));
    // Kaynak 30 kare verir; 15'e düşüp takılmak burada yakalanır.
    for i in 0..2 {
        let speed = (frames(i) - before[i]) / 5;
        assert!(speed >= 22, "saniyede {speed} kare");
    }
}

#[test]
fn degistirilen_parmak_iziyle_baglanti_kurulmaz() {
    let hall = Arc::new(Hall::default());
    hall.tamper.store(true, Ordering::Release);
    let (a, b) = (person(&hall, "a", Synthetic::new(60)), person(&hall, "b", Synthetic::new(180)));
    a.join();
    b.join();
    a.engine.set_camera(true, None);
    let sa = session(&a.engine);
    std::thread::sleep(Duration::from_secs(8));
    assert!(a.engine.report().is_empty() && b.engine.report().is_empty(), "sahte parmak izi kabul edildi");
    assert!(seen(&b.engine, &sa, Kind::Camera).is_none());
}

#[test]
fn sunucu_dusururse_yeni_oturumla_donulur_ve_kamera_kapali_baslar() {
    let hall = Arc::new(Hall::default());
    let (a, b) = (person(&hall, "a", Synthetic::new(60)), person(&hall, "b", Synthetic::new(180)));
    a.join();
    b.join();
    a.engine.set_camera(true, None);
    let old = session(&a.engine);
    until("görüntü", SOON, || seen(&b.engine, &old, Kind::Camera));
    hall.kick(&old);
    until("yeni oturum", Duration::from_secs(40), || {
        let now = session(&a.engine);
        (now != old && a.engine.state()["status"] == "on" && b.engine.report().iter().any(|r| r.session == now)).then_some(())
    });
    assert_eq!(a.engine.state()["camera"], false);
    assert_eq!(a.devices.cameras.load(Ordering::Acquire), 0);
    let now = session(&a.engine);
    until("ses sürüyor", SOON, || (hears(&b.engine, &now, Duration::from_millis(500)) > 0.001).then_some(()));
}

#[test]
fn besinci_kamera_ve_ikinci_ekran_geri_cevrilir_sokulen_kamera_kapanir() {
    let hall = Arc::new(Hall::default());
    let small = |i: u8| {
        let mut devices = Synthetic::new(20 + i * 40);
        (devices.camera, devices.screen) = ((320, 180, 10), (640, 360, 5));
        devices
    };
    let people: Vec<_> = (0..5).map(|i| person(&hall, &format!("k{i}"), small(i))).collect();
    people.iter().for_each(Person::join);
    for p in &people[..4] {
        p.engine.set_camera(true, None);
    }
    until("dört kamera", SOON, || people[..4].iter().all(|p| p.engine.state()["camera"] == true).then_some(()));
    people[4].engine.set_camera(true, None);
    until("dolu uyarısı", SOON, || (people[4].engine.state()["notice"]["code"] == "camera_full").then_some(()));
    assert_eq!(people[4].devices.cameras.load(Ordering::Acquire), 0, "yer yokken kamera açıldı");

    people[0].engine.share_screen(None, true);
    until("ekran", SOON, || (people[0].engine.state()["screen"] == true).then_some(()));
    people[1].engine.share_screen(None, true);
    until("meşgul uyarısı", SOON, || (people[1].engine.state()["notice"]["code"] == "screen_busy").then_some(()));
    assert_eq!(people[1].devices.screens.load(Ordering::Acquire), 0);

    people[2].devices.broken.store(true, Ordering::Release);
    until("kamera koptu", SOON, || (people[2].engine.state()["notice"]["code"] == "camera_lost").then_some(()));
    people[4].engine.set_camera(true, None);
    until("boşalan yer", SOON, || (people[4].engine.state()["camera"] == true).then_some(()));
}

#[test]
fn ses_aygiti_yoksa_nedeni_soylenir_goruntu_yine_gider() {
    let hall = Arc::new(Hall::default());
    let deaf = Synthetic { audio_problem: Some("sound_missing"), ..Synthetic::new(60) };
    let (a, b) = (person(&hall, "a", deaf), person(&hall, "b", Synthetic::new(180)));
    a.join();
    b.join();
    assert_eq!(a.engine.state()["notice"]["code"], "sound_missing");
    assert!(b.engine.state()["notice"].is_null());
    a.engine.set_camera(true, None);
    let id = session(&a.engine);
    until("görüntü", SOON, || seen(&b.engine, &id, Kind::Camera));
}

#[test]
fn ekranin_sesi_yalnizca_paylasim_surerken_gider() {
    let hall = Arc::new(Hall::default());
    let (a, b) = (person(&hall, "a", Synthetic::new(60)), person(&hall, "b", Synthetic::new(180)));
    a.join();
    b.join();
    until("bağlantı", SOON, || connected(&a.engine, 1).and(connected(&b.engine, 1)));
    let (sa, sb) = (session(&a.engine), session(&b.engine));
    b.engine.set_muted(true);
    until("susturma duyuruldu", SOON, || peers(&a.engine)[0]["muted"].as_bool().filter(|m| *m));
    assert_eq!(b.engine.state()["sound"], false);
    assert!(hears_screen(&a.engine, &sb, Duration::from_secs(1)) < 0.0001, "paylaşmadan ses gidiyor");

    b.engine.share_screen(None, true);
    until("ekranın sesi a'da", SOON, || (hears_screen(&a.engine, &sb, Duration::from_millis(300)) > 0.001).then_some(()));
    assert_eq!(b.engine.state()["sound"], true);
    std::thread::sleep(Duration::from_secs(1));
    assert!(hears(&a.engine, &sb, Duration::from_secs(1)) < 0.0001, "ekranın sesi mikrofon hattına karıştı");
    assert_eq!(peers(&a.engine)[0]["speaking"], false, "ekranın sesi konuşma sayıldı");
    assert!(hears_screen(&b.engine, &sa, Duration::from_millis(500)) < 0.0001);

    // Ses istenmeden yeniden paylaşılınca görüntü sürer, ses kesilir.
    b.engine.share_screen(None, false);
    until("ses kaynağı kapandı", SOON, || (b.devices.sounds.load(Ordering::Acquire) == 0).then_some(()));
    until("ses kesildi", SOON, || (hears_screen(&a.engine, &sb, Duration::from_millis(500)) < 0.0001).then_some(()));
    assert!(seen(&a.engine, &sb, Kind::Screen).is_some());
    assert_eq!(b.engine.state()["sound"], false);

    b.engine.share_screen(None, true);
    until("ses geri geldi", SOON, || (hears_screen(&a.engine, &sb, Duration::from_millis(300)) > 0.001).then_some(()));
    b.engine.stop_screen();
    until("ses de kapandı", SOON, || (b.devices.sounds.load(Ordering::Acquire) == 0).then_some(()));
}

#[test]
fn bilgisayarin_sesi_alinamazsa_goruntu_yine_gider() {
    let hall = Arc::new(Hall::default());
    let quiet = Synthetic { soundless: true, ..Synthetic::new(180) };
    let (a, b) = (person(&hall, "a", Synthetic::new(60)), person(&hall, "b", quiet));
    a.join();
    b.join();
    until("bağlantı", SOON, || connected(&a.engine, 1));
    b.engine.share_screen(None, true);
    let sb = session(&b.engine);
    until("b'nin ekranı a'da", SOON, || seen(&a.engine, &sb, Kind::Screen));
    until("nedeni söylendi", SOON, || (b.engine.state()["notice"]["code"] == "sound_unavailable").then_some(()));
    assert_eq!(b.engine.state()["sound"], false);
}
