//! Gerçek sunucu, gerçek şifreleme, üretilmiş ses ve görüntü. `desktop/e2e.sh --call` çalıştırır.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{link, near, peers, seen, session, until, Synthetic};
use mimir_call::server::Group;
use mimir_call::{Engine, Kind};
use mimir_client::background::run;
use mimir_client::{Client, Error, Store};

const SOON: Duration = Duration::from_secs(30);

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} yok; desktop/e2e.sh --call ile çalıştır"))
}

struct Person {
    client: Arc<Client>,
    engine: Arc<Engine>,
    devices: Arc<Synthetic>,
    stop: Arc<AtomicBool>,
}

impl Person {
    fn new(name: &str, devices: Synthetic) -> Self {
        let client = Arc::new(Client::new(&env("MIMIR_TEST_URL"), Arc::new(Store::in_memory([7; 32]).unwrap())).unwrap());
        // Giriş uçları dakikada on denemeyle sınırlı.
        let begun = Instant::now();
        while let Err(e) = client.login(name, &env("MIMIR_TEST_PASSWORD")) {
            assert!(begun.elapsed() < Duration::from_secs(90), "giriş: {e:?}");
            std::thread::sleep(Duration::from_secs(5));
        }
        client.start().unwrap();
        let devices = Arc::new(devices);
        let engine = Arc::new(Engine::new(devices.clone(), |_| {}).unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let (c, e, s) = (client.clone(), engine.clone(), stop.clone());
        std::thread::spawn(move || run(&c, &s, move |update| e.on_update(&update)));
        Self { client, engine, devices, stop }
    }

    fn join(&self, group: &str) -> mimir_client::Result<()> {
        let server = Group { client: self.client.clone(), conversation: group.to_owned() };
        self.engine.join(Arc::new(server), group, false).map(drop)
    }

    fn notice(&self, code: &str) -> Option<()> {
        (self.engine.state()["notice"]["code"] == code).then_some(())
    }
}

impl Drop for Person {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn grup_aramasi_uctan_uca() {
    let devices = |i: usize| {
        let mut devices = Synthetic::new(30 + i as u8 * 35);
        (devices.camera, devices.screen) = ((640, 360, 15), (1280, 720, 10));
        devices
    };
    let names = ["deniz", "ece", "firat", "gizem", "hale"];
    let people: Vec<_> = names.iter().enumerate().map(|(i, name)| Person::new(name, devices(i))).collect();
    let stranger = Person::new("irem", devices(5));
    let members: Vec<_> = people[1..].iter().map(|p| p.client.me().unwrap().id).collect();
    let group = people[0].client.create_group("Arama", &members, false).unwrap();
    std::thread::sleep(Duration::from_secs(2));

    assert!(matches!(stranger.join(&group), Err(Error::Refused(403 | 404, _))), "üye olmayan aramaya girdi");
    assert!(stranger.engine.state().is_null());
    assert_eq!(stranger.devices.microphones.load(Ordering::Acquire), 0, "reddedilen aramada mikrofon açıldı");

    let begun = Instant::now();
    people.iter().for_each(|p| p.join(&group).unwrap());
    until("beşli ağ", Duration::from_secs(60), || {
        people.iter().all(|p| p.engine.report().len() == 4).then_some(())
    });
    println!("beş kişi {:?} içinde bağlandı", begun.elapsed());
    let ids: Vec<_> = people.iter().map(|p| session(&p.engine)).collect();
    std::thread::sleep(Duration::from_secs(2));
    for p in &people {
        for report in p.engine.report() {
            assert!(report.audio_energy > 0.005, "ses gelmiyor: {report:?}");
        }
    }

    for p in &people[..4] {
        p.engine.set_camera(true, None);
    }
    for (i, viewer) in people.iter().enumerate() {
        for (j, id) in ids[..4].iter().enumerate().filter(|(j, _)| *j != i) {
            let (_, _, shade) = until("kameralar", SOON, || seen(&viewer.engine, id, Kind::Camera));
            assert!(near(shade, 30 + j as u8 * 35), "{j} yerine başka görüntü: {shade}");
        }
    }
    people[4].engine.set_camera(true, None);
    until("beşinci kamera reddi", SOON, || people[4].notice("camera_full"));
    assert_eq!(people[4].devices.cameras.load(Ordering::Acquire), 0);

    people[4].engine.share_screen(None, true);
    for viewer in &people[..4] {
        until("ekran", SOON, || seen(&viewer.engine, &ids[4], Kind::Screen));
    }
    people[0].engine.share_screen(None, true);
    until("ikinci ekran reddi", SOON, || people[0].notice("screen_busy"));
    people[4].engine.stop_screen();
    until("ekran bitti", SOON, || seen(&people[0].engine, &ids[4], Kind::Screen).is_none().then_some(()));
    people[0].engine.share_screen(None, true);
    until("boşalan ekranı alan", SOON, || seen(&people[1].engine, &ids[0], Kind::Screen));
    for report in people[0].engine.report() {
        println!("{report:?}");
    }

    people[1].engine.set_muted(true);
    until("susturma", SOON, || {
        peers(&people[2].engine).iter().any(|p| p["session"] == ids[1].as_str() && p["muted"] == true).then_some(())
    });
    std::thread::sleep(Duration::from_millis(500));
    let energy = || link(&people[2].engine, &ids[1]).unwrap().audio_energy;
    let before = energy();
    std::thread::sleep(Duration::from_secs(1));
    assert!(energy() - before < 0.0001, "susturulan ses gidiyor");

    // Kirası silinen kişi kendiliğinden yeni oturumla döner; kamerası kapalı başlar.
    people[3].client.leave_call(&group, &ids[3]).unwrap();
    until("geri dönüş", Duration::from_secs(60), || {
        let now = session(&people[3].engine);
        (now != ids[3] && people[3].engine.report().len() == 4).then_some(())
    });
    assert_eq!(people[3].devices.cameras.load(Ordering::Acquire), 0, "yeni oturumda kamera kendiliğinden açıldı");

    // Aynı hesabın ikinci cihazı aramayı devralır; ilki geri dönüp onu düşürmez.
    let second = Person::new(names[4], devices(4));
    second.join(&group).unwrap();
    until("ilk cihaz çekildi", SOON, || (people[4].engine.state()["status"] == "replaced").then_some(()));
    // Eski cihaz onaylamadan ötekiler yeni cihaza bağlanmaz: sunucu hesaba cihaz ekleyip aramaya giremesin.
    std::thread::sleep(Duration::from_secs(5));
    assert!(second.engine.report().is_empty(), "onaysız cihaz bağlandı");
    let own = people[4].client.security(&people[4].client.me().unwrap().id).unwrap();
    let new = own.devices.iter().find(|d| !d.trusted).expect("onay bekleyen cihaz");
    people[4].client.approve_own_device(&new.device_id, &new.curve25519).unwrap();
    // Cihaz listesi en çok dakikada bir yenilenir; üstüne bir teklif denemesi daha sürebilir.
    until("ikinci cihaz bağlandı", Duration::from_secs(90), || (second.engine.report().len() == 4).then_some(()));
    let taken = session(&second.engine);
    std::thread::sleep(Duration::from_secs(20));
    assert_eq!(session(&second.engine), taken, "iki cihaz birbirini atıyor");
    assert_eq!(people[4].devices.microphones.load(Ordering::Acquire), 0);
    second.engine.leave();

    people[2].engine.leave();
    assert_eq!(people[2].devices.cameras.load(Ordering::Acquire), 0);
    assert_eq!(people[2].devices.microphones.load(Ordering::Acquire), 0);
    until("ayrılan listeden düştü", SOON, || (peers(&people[0].engine).len() == 2).then_some(()));
    people.iter().for_each(|p| p.engine.leave());
    until("arama bitti", SOON, || {
        people[0].client.group_call(&group).unwrap()["participants"].as_array().unwrap().is_empty().then_some(())
    });
}
