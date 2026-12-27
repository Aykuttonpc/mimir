//! Arama kalitesi ölçümü: gerçek motor, üretilmiş ses ve görüntü, sanal ağda bozulan hatlar (Linux).
//! Kısa kip: `cargo test -p mimir-call --test quality`. Uzun kip: `... -- --ignored uzun`, ortam
//! değişkenleri KALITE (senaryo adında aranacak metin), KALITE_TUR (yineleme), MIMIR_COTURN (coturn kök dizini).
#![cfg(target_os = "linux")]
#![allow(dead_code)]

#[path = "../../src/engine.rs"]
mod engine;
#[path = "../../src/fanout.rs"]
mod fanout;
#[path = "../../src/frame.rs"]
mod frame;
#[path = "../../src/hub.rs"]
mod hub;
#[path = "../../src/media.rs"]
mod media;
#[path = "../../src/route.rs"]
mod route;
#[path = "../../src/server.rs"]
mod server;

mod hall;
mod link;
mod measure;
mod net;
mod sources;

use std::sync::Arc;
use std::time::{Duration, Instant};

use engine::Engine;
use hall::{Door, Hall, ROOM};
use hub::Kind;
use measure::{counters, memory_mb, processor, view, voice, Counters, Picture, Voice, Watcher};
use mimir_crypto::call::Showing;
use net::{Line, Net};
use sources::{Log, Synthetic};

/// Hattın bir süreliğine aldığı hâl; `skip` saniye beklenir, `measure` saniye ölçülür.
#[derive(Clone, Copy)]
struct Phase {
    name: &'static str,
    line: Line,
    skip: u64,
    measure: u64,
}

/// 1. kişinin ağında ikinci evrenin başında olan.
#[derive(Clone, Copy)]
enum Switch {
    /// Başka adresli karta geçer; motor değişimi kendisi fark etmeli.
    Unnoticed,
    /// Aynısı, motora anında haber verilerek: ulaşılabilecek en iyi süre.
    Told,
    /// Kart bu kadar saniye kapanır, aynı adresle döner; ölçüm dönüşte başlar.
    Blink(u64),
}

struct Scenario {
    name: String,
    people: usize,
    cameras: usize,
    screen: bool,
    relay: bool,
    muted: bool,
    switch: Option<Switch>,
    phases: Vec<Phase>,
}

impl Scenario {
    fn new(name: impl Into<String>, line: Line) -> Self {
        let phases = vec![Phase { name: "", line, skip: 12, measure: 20 }];
        Self { name: name.into(), people: 2, cameras: 2, screen: false, relay: false, muted: false, switch: None, phases }
    }

    fn with(mut self, people: usize, cameras: usize, screen: bool) -> Self {
        (self.people, self.cameras, self.screen) = (people, cameras, screen);
        self
    }
}

struct Person {
    engine: Arc<Engine>,
    door: Arc<Door>,
    log: Arc<Log>,
    session: String,
}

/// Bir evrenin sonucu. Sayaçlar bütün bağlantıların ortalaması, `voice` ile `camera` 0. kişinin 1. kişiden aldığıdır.
#[derive(Debug, Clone, Default)]
struct Result {
    name: String,
    first_voice_ms: f64,
    first_camera_ms: f64,
    voice: Voice,
    camera: Picture,
    screen: Picture,
    concealed: f64,
    concealed_worst: f64,
    buffer_ms: f64,
    fec: f64,
    voice_kbps: f64,
    camera_kbps: f64,
    camera_height: f64,
    camera_qp: f64,
    camera_frozen: f64,
    /// Kameranın işlemci ve bant yüzünden kısık kaldığı sürenin yüzdesi (bütün gönderenler).
    limited: [f64; 2],
    target_kbps: f64,
    screen_kbps: f64,
    screen_qp: f64,
    up_kbps: f64,
    available_kbps: f64,
    processor: f64,
    memory_mb: f64,
    routes: String,
}

impl Result {
    fn print(&self) {
        let r = self;
        println!(
            "{:<26} ses: gec {:>4.0}/{:<4.0} gizl %{:<5.2} enkotu %{:<5.2} tampon {:>3.0} bozul {:>4.1}dB delik %{:<5.2} enuzun {:>5.0} fec {:>4.0} {:>3.0}k | kam: {:>4.1}fps {:>4.0}p {:>5.0}k qp{:>3.0} gec {:>4.0}/{:<4.0} donuk %{:<4.1} enuzun {:>5.0} psnr {:>4.1} | ekr: {:>4.1}fps {:>5.0}k qp{:>3.0} gec {:>4.0}/{:<4.0} psnr {:>4.1} | yük {:>5.0}k tahmin {:>5.0}k kısık i{:.0}/b{:.0} hedef {:>4.0}k cpu %{:<4.0} bellek {:>4.0} ilk {:>4.0}/{:<5.0} {}",
            r.name, r.voice.late_p50, r.voice.late_p95, r.concealed, r.concealed_worst, r.buffer_ms, r.voice.damage, r.voice.holes, r.voice.longest_ms, r.fec, r.voice_kbps,
            r.camera.fps, r.camera_height, r.camera_kbps, r.camera_qp, r.camera.late_p50, r.camera.late_p95, r.camera.stuck, r.camera.longest_ms, r.camera.likeness,
            r.screen.fps, r.screen_kbps, r.screen_qp, r.screen.late_p50, r.screen.late_p95, r.screen.likeness,
            r.up_kbps, r.available_kbps, r.limited[0], r.limited[1], r.target_kbps, r.processor, r.memory_mb, r.first_voice_ms, r.first_camera_ms, r.routes,
        );
    }
}

struct Room {
    net: Net,
    people: Vec<Person>,
    runtime: tokio::runtime::Runtime,
    watcher: Option<Watcher>,
    joined: Instant,
}

impl Room {
    fn new(scenario: &Scenario) -> Self {
        for speaker in 0..scenario.people {
            sources::speech(speaker);
        }
        if scenario.cameras > 0 {
            sources::picture(Kind::Camera, 0);
        }
        if scenario.screen {
            sources::picture(Kind::Screen, 0);
        }
        let net = Net::new(scenario.people, scenario.relay);
        let hall = Arc::new(Hall::default());
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).thread_name(sources::OWN_THREAD).enable_all().build().unwrap();
        let mut room = Self { net, people: Vec::new(), runtime, watcher: None, joined: Instant::now() };
        for index in 0..scenario.people {
            room.net.shape(index, scenario.phases[0].line);
            let log = Arc::new(Log::default());
            let devices = Arc::new(Synthetic { speaker: index, log: log.clone() });
            // Motor ve iş parçacıkları kişinin kendi ağında doğar.
            let engine = room.net.within(index, || Arc::new(Engine::new(devices, |_| {}).unwrap()));
            let user = format!("k{index}");
            hall.engines.lock().unwrap().push((user.clone(), Arc::downgrade(&engine)));
            let relay = scenario.relay.then(|| format!("10.9.{}.1", 100 + index));
            let door = Arc::new(Door { hall: hall.clone(), user, relay });
            room.people.push(Person { engine, door, log, session: String::new() });
        }
        room
    }

    fn join(&mut self, scenario: &Scenario) {
        // 0. kişi en son girer: ilk ses ve ilk kare süresi onun katılmasından ölçülür.
        for index in (0..scenario.people).rev() {
            if index == 0 {
                let place = self.net.places[0].id.clone();
                let (hub, from, log) = (self.people[0].engine.hub(), self.people[1].session.clone(), self.people[1].log.clone());
                std::thread::sleep(Duration::from_millis(1500));
                self.watcher = Some(Watcher::new(place, hub, from, log));
                self.joined = Instant::now();
            }
            let (engine, door) = (self.people[index].engine.clone(), self.people[index].door.clone());
            self.net.within(index, move || engine.join(door, ROOM, scenario.muted).unwrap());
            let person = &mut self.people[index];
            person.session = person.engine.state()["session"].as_str().unwrap().to_owned();
            // 1. kişi hem kamera hem ekran açar; ölçülen hep odur.
            if (1..=scenario.cameras).contains(&index) || (index == 0 && scenario.cameras >= scenario.people) {
                person.engine.set_camera(true, None);
            }
            if scenario.screen && index == 1 {
                person.engine.share_screen(None, false);
            }
        }
        let stage = Some(self.people[1].session.clone());
        for (index, person) in self.people.iter().enumerate() {
            person.engine.set_showing(Showing::Full, stage.clone().filter(|_| index != 1 && scenario.people > 2));
        }
    }

    /// Her kişinin her bağlantısının sayaçları.
    fn counters(&self) -> Vec<Vec<(String, Counters)>> {
        self.net
            .places
            .iter()
            .map(|place| {
                let links = link::of(&place.id);
                links.iter().map(|l| (l.session.clone(), counters(self.runtime.block_on(l.stats())))).collect()
            })
            .collect()
    }

    fn measure(&self, name: String, from: Instant, length: Duration) -> Result {
        let before = (self.counters(), self.net.places.iter().map(|p| processor(&p.id)).sum::<f64>(), Instant::now());
        std::thread::sleep((from + length).saturating_duration_since(Instant::now()));
        let after = self.counters();
        let seconds = before.2.elapsed().as_secs_f64();
        let used = self.net.places.iter().map(|p| processor(&p.id)).sum::<f64>() - before.1;
        let to = Instant::now();
        let watcher = self.watcher.as_ref().unwrap();
        let mut out = Result {
            name,
            voice: voice(watcher, 1, &self.people[1].log, from, to),
            camera: view(watcher, Kind::Camera, from, to),
            screen: view(watcher, Kind::Screen, from, to),
            processor: used / seconds / self.people.len() as f64 * 100.0,
            memory_mb: memory_mb(),
            ..Default::default()
        };
        let mut pairs = 0.0;
        for (index, (old, new)) in before.0.iter().zip(&after).enumerate() {
            for (session, n) in new {
                let zero = Counters::default();
                // Ölçüm sırasında yeniden kurulan bağlantının sayaçları sıfırdan başlar.
                let o = old.iter().find(|(s, o)| s == session && o.samples <= n.samples).map_or(&zero, |(_, o)| o);
                pairs += 1.0;
                let hidden = (n.concealed - n.silent - o.concealed + o.silent) * 100.0 / (n.samples - o.samples).max(1.0);
                out.concealed += hidden;
                out.concealed_worst = out.concealed_worst.max(hidden);
                out.buffer_ms += (n.buffer - o.buffer) * 1000.0 / (n.emitted - o.emitted).max(1.0);
                out.fec += n.fec - o.fec;
                out.voice_kbps += (n.voice_sent_bytes - o.voice_sent_bytes) * 8.0 / 1000.0 / seconds;
                out.up_kbps += (n.sent_bytes - o.sent_bytes) * 8.0 / 1000.0 / seconds / self.people.len() as f64;
                out.available_kbps += n.available / 1000.0;
                (0..2).for_each(|k| out.limited[k] += (n.limited[k] - o.limited[k]) * 100.0 / seconds);
                out.target_kbps += n.target / 1000.0;
                if !out.routes.contains(&n.route) {
                    out.routes += &format!("{} ", n.route);
                }
                if index == 0 && *session == self.people[1].session {
                    let frames = |k: usize| (n.video[k][0] - o.video[k][0]).max(1.0);
                    let rate = |k: usize| (n.video[k][3] - o.video[k][3]) * 8.0 / 1000.0 / seconds;
                    (out.camera_kbps, out.screen_kbps) = (rate(0), rate(1));
                    (out.camera_qp, out.screen_qp) = ((n.video[0][1] - o.video[0][1]) / frames(0), (n.video[1][1] - o.video[1][1]) / frames(1));
                    out.camera_frozen = n.video[0][2] - o.video[0][2];
                    out.camera_height = n.height[0];
                }
            }
        }
        let [cpu, band] = &mut out.limited;
        for value in [&mut out.concealed, &mut out.buffer_ms, &mut out.voice_kbps, &mut out.available_kbps, &mut out.target_kbps, cpu, band] {
            *value /= f64::max(pairs, 1.0);
        }
        out
    }

    fn firsts(&self, out: &mut Result) {
        let watcher = self.watcher.as_ref().unwrap();
        let after = |at: Option<Instant>| at.map_or(-1.0, |at| (at - self.joined).as_secs_f64() * 1000.0);
        out.first_voice_ms = after(voice(watcher, 1, &self.people[1].log, self.joined, Instant::now()).first);
        out.first_camera_ms = after(view(watcher, Kind::Camera, self.joined, Instant::now()).first);
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.watcher = None;
        for person in &self.people {
            person.engine.leave();
        }
        std::thread::sleep(Duration::from_millis(700));
        // Ağlar silinmeden önce motorların iş parçacıkları bitmeli.
        self.people.clear();
    }
}

fn play(scenario: &Scenario) -> Vec<Result> {
    let mut room = Room::new(scenario);
    room.join(scenario);
    let mut results = Vec::new();
    for (n, phase) in scenario.phases.iter().enumerate() {
        if n > 0 {
            match scenario.switch {
                // Karşıdaki 1. kişi başka ağa geçer: ölçülen, onun sesinin geri gelme süresi.
                Some(Switch::Blink(seconds)) => room.net.blink(1, Duration::from_secs(seconds)),
                Some(change) => {
                    room.net.plug(1, "b", false);
                    room.net.unplug(1, "a");
                    if matches!(change, Switch::Told) {
                        room.people[1].engine.network_changed();
                    }
                }
                None => (0..scenario.people).for_each(|index| room.net.shape(index, phase.line)),
            }
        }
        std::thread::sleep(Duration::from_secs(phase.skip));
        let name = [scenario.name.as_str(), phase.name].join(if phase.name.is_empty() { "" } else { "/" });
        let mut result = room.measure(name, Instant::now(), Duration::from_secs(phase.measure));
        if n == 0 {
            room.firsts(&mut result);
        }
        result.print();
        results.push(result);
    }
    results
}

fn scenarios() -> Vec<Scenario> {
    let clean = Line { delay_ms: 15, jitter_ms: 2, ..Default::default() };
    let mut all = vec![Scenario::new("temiz", clean)];
    for loss in [2.0, 5.0, 10.0, 20.0] {
        all.push(Scenario::new(format!("kayip{loss}"), Line { loss, delay_ms: 30, jitter_ms: 5, ..clean }));
    }
    all.push(Scenario::new("obek5", Line { loss: 5.0, burst: 4.0, delay_ms: 30, jitter_ms: 5, ..clean }));
    all.push(Scenario::new("obek10", Line { loss: 10.0, burst: 6.0, delay_ms: 30, jitter_ms: 5, ..clean }));
    for (delay_ms, jitter_ms) in [(50, 15), (150, 40), (300, 60)] {
        all.push(Scenario::new(format!("gecikme{delay_ms}"), Line { delay_ms, jitter_ms, ..clean }));
    }
    for up_kbit in [128, 256, 512, 1000, 2000] {
        all.push(Scenario::new(format!("yukleme{up_kbit}"), Line { up_kbit, ..clean }));
    }
    for up_kbit in [512, 1000, 2000] {
        all.push(Scenario::new(format!("ekran{up_kbit}"), Line { up_kbit, ..clean }).with(2, 0, true));
    }
    all.push(Scenario::new("ekran-temiz", clean).with(2, 0, true));
    all.push(Scenario::new("ekran-kamera2000", Line { up_kbit: 2000, ..clean }).with(2, 2, true));
    all.push(Scenario::new("ekran-kayip5", Line { loss: 5.0, delay_ms: 30, jitter_ms: 5, ..clean }).with(2, 0, true));
    let wide = Line { up_kbit: 3000, ..clean };
    let mut drop = Scenario::new("dusus", wide);
    drop.phases = vec![
        Phase { name: "once", line: wide, skip: 15, measure: 10 },
        Phase { name: "ilk8sn", line: Line { up_kbit: 300, ..clean }, skip: 0, measure: 8 },
        Phase { name: "dar", line: Line { up_kbit: 300, ..clean }, skip: 2, measure: 10 },
        Phase { name: "donus10sn", line: wide, skip: 0, measure: 10 },
        Phase { name: "sonra", line: wide, skip: 5, measure: 10 },
    ];
    all.push(drop);
    for (name, change) in [
        ("ag-degisimi-kendi", Switch::Unnoticed),
        ("ag-degisimi-haberli", Switch::Told),
        ("kisa-kopma2", Switch::Blink(2)),
        ("kisa-kopma8", Switch::Blink(8)),
    ] {
        let mut switch = Scenario::new(name, clean);
        switch.switch = Some(change);
        switch.phases.push(Phase { name: "gecis", line: clean, skip: 0, measure: 25 });
        all.push(switch);
    }
    let mut quiet = Scenario::new("susturulmus", clean).with(2, 0, false);
    quiet.muted = true;
    all.push(quiet);
    all.push(Scenario::new("yalniz-ses", clean).with(2, 0, false));
    for (people, cameras) in [(4, 0), (4, 4), (8, 0), (8, 4)] {
        all.push(Scenario::new(format!("kisi{people}-kam{cameras}"), clean).with(people, cameras, false));
    }
    for (people, cameras, up_kbit) in [(4, 4, 2000), (4, 4, 5000), (4, 4, 10000), (8, 0, 1000), (8, 4, 2000), (8, 4, 5000), (8, 4, 10000)] {
        all.push(Scenario::new(format!("kisi{people}-kam{cameras}-{up_kbit}"), Line { up_kbit, ..clean }).with(people, cameras, false));
    }
    if net::relay_root().is_some() {
        for (people, cameras) in [(2, 2), (4, 4), (8, 0)] {
            let mut relay = Scenario::new(format!("aktarma{people}"), clean).with(people, cameras, false);
            relay.relay = true;
            all.push(relay);
        }
    }
    all
}

/// Yaklaşık bir dakika. Sınırlar ölçülenin epey üstünde: yavaş makinede de yalnız gerçek gerileme düşürsün.
#[test]
fn kisa_olcum() {
    if !net::enter("kisa_olcum") {
        return;
    }
    let clean = Line { delay_ms: 15, jitter_ms: 2, ..Default::default() };
    let lossy = Line { loss: 5.0, delay_ms: 30, jitter_ms: 5, ..clean };
    let mut calls = Scenario::new("kisa", clean);
    calls.phases = vec![
        Phase { name: "temiz", line: clean, skip: 5, measure: 6 },
        Phase { name: "kayip5", line: lossy, skip: 3, measure: 10 },
        Phase { name: "dar300", line: Line { up_kbit: 300, ..clean }, skip: 10, measure: 8 },
    ];
    let steady = play(&calls);
    let mut calls = Scenario::new("kisa", clean);
    calls.switch = Some(Switch::Unnoticed);
    calls.phases = vec![Phase { name: "ag", line: clean, skip: 3, measure: 2 }, Phase { name: "gecis", line: clean, skip: 0, measure: 10 }];
    let moved = play(&calls);

    let mut wrong = Vec::new();
    let mut check = |result: &Result, what: &str, value: f64, limit: f64| {
        if value > limit {
            wrong.push(format!("{}: {what} {value:.1}, sınır {limit}", result.name));
        }
    };
    let (clean, lossy, narrow, moved) = (&steady[0], &steady[1], &steady[2], &moved[1]);
    check(clean, "ses gecikmesi (ms)", clean.voice.late_p95, 300.0);
    check(clean, "duyulmayan konuşma (%)", clean.voice.holes, 3.0);
    check(clean, "donuk kamera (%)", clean.camera.stuck, 10.0);
    check(clean, "ilk ses (ms)", clean.first_voice_ms, 4000.0);
    check(lossy, "gizlenen ses (%)", lossy.concealed, 8.0);
    check(lossy, "duyulmayan konuşma (%)", lossy.voice.holes, 6.0);
    // Bant yetmeyince görüntü bozulabilir, konuşma sürmeli.
    check(narrow, "duyulmayan konuşma (%)", narrow.voice.holes, 6.0);
    check(narrow, "ses gecikmesi (ms)", narrow.voice.late_p50, 900.0);
    check(moved, "ağ değişince ses boşluğu (ms)", moved.voice.longest_ms, 2500.0);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
#[ignore = "uzun ölçüm; elle çalıştırılır"]
fn uzun_olcum() {
    if !net::enter("uzun_olcum") {
        return;
    }
    let wanted = std::env::var("KALITE").unwrap_or_default();
    let wanted: Vec<&str> = wanted.split(',').collect();
    let rounds = std::env::var("KALITE_TUR").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    for _ in 0..rounds {
        for scenario in scenarios().iter().filter(|s| wanted.iter().any(|w| s.name.contains(w))) {
            play(scenario);
        }
    }
}
