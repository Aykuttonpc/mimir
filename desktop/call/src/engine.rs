//! Aramanın yürütücüsü. Kararları `CallCore` verir; burada bağlantılar kurulur, aygıtlar açılır
//! ve sonuçlar geri bildirilir. Bütün durum tek görevde yaşar, dışarısı ileti gönderir.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use libwebrtc::audio_source::native::NativeAudioSource;
use libwebrtc::audio_source::AudioSourceOptions;
use libwebrtc::audio_track::RtcAudioTrack;
use libwebrtc::peer_connection_factory::native::PeerConnectionFactoryExt;
use libwebrtc::peer_connection_factory::PeerConnectionFactory;
use libwebrtc::stats::RtcStats;
use mimir_client::background::Update;
use mimir_client::{Error, Result};
use mimir_crypto::call::{
    CallAction, CallCore, CallEvent, CallView, LinkState, SendPlan, Showing, SignalKind, Source,
};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::runtime::{Handle, Runtime};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;

use crate::fanout::{Fanout, Quality};
use crate::hub::{Hub, Kind};
use crate::link::{ice_servers, Link};
use crate::media::{Audio, Devices, Guard, Sink, SoundSink};
use crate::route::Route;
use crate::server::{participants, BeatReply, Server};

/// Kendi görüntümüzün anahtarı.
pub const SELF: &str = "self";

const ROUTE: Duration = Duration::from_secs(1);
const TICK: Duration = Duration::from_millis(100);
const LEVELS: Duration = Duration::from_millis(300);
const SPEAKING: f64 = 0.02;
/// TURN parolası süreli; uzun aramada yeni bağlantılar için tazelenir.
const TURN_FRESH: Duration = Duration::from_secs(30 * 60);
const REJOIN_WAIT: Duration = Duration::from_secs(3);
const REJOIN_TRIES: u32 = 40;

/// Aygıtın kendisi değil kullanıcı vazgeçti.
pub(crate) const CANCELLED: &str = "cancelled";

/// Kendi mikrofonumuzun ölçümünden ayırt etmek için.
const SOUND: &str = "ekran-sesi";

type Notify = Arc<dyn Fn(Value) + Send + Sync>;

enum Msg {
    Event(CallEvent),
    Camera { on: bool, device: Option<String> },
    Screen { source: Option<String>, sound: bool },
    /// `sound`: istenen ekran sesi açılabildi mi; istenmediyse boş.
    Captured { source: Source, run: u64, result: std::result::Result<Guard, String>, sound: Option<bool> },
    CaptureEnded { source: Source, run: u64 },
    Report(tokio::sync::oneshot::Sender<Vec<LinkReport>>),
    Leave,
}

struct Active {
    conversation: String,
    tx: UnboundedSender<Msg>,
    done: std::sync::mpsc::Receiver<()>,
}

pub struct Engine {
    runtime: Runtime,
    devices: Arc<dyn Devices>,
    hub: Arc<Hub>,
    notify: Notify,
    active: Mutex<Option<Active>>,
    state: Arc<Mutex<Value>>,
}

/// Bir bağlantının ölçümleri; sınamalar ve sorun giderme için.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkReport {
    pub session: String,
    pub audio_level: f64,
    pub audio_energy: f64,
    /// Paylaşılan ekranın sesi.
    pub sound_energy: f64,
    pub camera_frames: u32,
    pub camera_width: u32,
    pub screen_frames: u32,
    pub screen_width: u32,
    pub sent_camera_width: u32,
    pub sent_screen_width: u32,
    pub sent_frames: u32,
    pub encoder: String,
    pub round_trip_ms: f64,
    /// Seçilen yol: host, srflx, prflx ya da relay.
    pub route: String,
}

impl Engine {
    pub fn new(devices: Arc<dyn Devices>, notify: impl Fn(Value) + Send + Sync + 'static) -> std::io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("mimir-arama")
            .enable_all()
            .build()?;
        Ok(Self {
            runtime,
            devices,
            hub: Arc::default(),
            notify: Arc::new(notify),
            active: Mutex::default(),
            state: Arc::new(Mutex::new(Value::Null)),
        })
    }

    pub fn hub(&self) -> Arc<Hub> {
        self.hub.clone()
    }

    /// Süren aramanın durumu; arama yoksa null.
    pub fn state(&self) -> Value {
        self.state.lock().unwrap().clone()
    }

    /// Kullanıcının isteğiyle çağrılır; mikrofon ancak sunucu kabul edince açılır.
    pub fn join(&self, server: Arc<dyn Server>, conversation: &str, muted: bool) -> Result<Value> {
        let mut active = self.active.lock().unwrap();
        stop(active.take());
        let (tx, rx) = unbounded_channel();
        let session = uuid::Uuid::new_v4().to_string();
        // Önce kayıt: katılma yanıtı dönmeden gelen teklifler kaybolmasın.
        let (finished, done) = std::sync::mpsc::channel();
        *active = Some(Active { conversation: conversation.to_owned(), tx: tx.clone(), done });
        drop(active);

        let joined = server.turn().and_then(|turn| Ok((turn, server.join(&session)?)));
        let (turn, others) = match joined {
            Ok(joined) => joined,
            Err(e) => {
                // Yanıt yolda kaybolduysa sunucu bizi içeride sanabilir.
                if matches!(e, Error::Network) {
                    server.leave(&session);
                }
                self.forget(&tx);
                return Err(e);
            }
        };
        let room = Room {
            conversation: conversation.to_owned(),
            server,
            devices: self.devices.clone(),
            hub: self.hub.clone(),
            notify: self.notify.clone(),
            state: self.state.clone(),
            tx,
        };
        let _context = self.runtime.enter();
        let mut call = Call::new(room, session, turn, muted);
        call.feed(CallEvent::Joined { participants: others });
        call.publish();
        self.runtime.spawn(async move {
            run(call, rx).await;
            drop(finished);
        });
        Ok(self.state())
    }

    fn forget(&self, tx: &UnboundedSender<Msg>) {
        let mut active = self.active.lock().unwrap();
        if active.as_ref().is_some_and(|a| a.tx.same_channel(tx)) {
            *active = None;
        }
    }

    /// Döndüğünde mikrofon, kamera ve ekran kapanmıştır; sunucuya haber arkadan gider.
    pub fn leave(&self) {
        let active = self.active.lock().unwrap().take();
        stop(active);
    }

    pub fn set_muted(&self, muted: bool) {
        self.tell(Msg::Event(CallEvent::SetMuted { muted }));
    }

    /// Kamera açıkken başka aygıt verilirse yalnızca aygıt değişir.
    pub fn set_camera(&self, on: bool, device: Option<String>) {
        self.tell(Msg::Camera { on, device });
    }

    /// `sound`: bilgisayarın sesi de gitsin mi.
    pub fn share_screen(&self, source: Option<String>, sound: bool) {
        self.tell(Msg::Screen { source, sound });
    }

    pub fn stop_screen(&self) {
        self.tell(Msg::Event(CallEvent::SetScreen { on: false }));
    }

    pub fn set_showing(&self, showing: Showing, pinned: Option<String>) {
        self.tell(Msg::Event(CallEvent::SetShowing { showing, pinned }));
    }

    pub fn network_changed(&self) {
        self.tell(Msg::Event(CallEvent::NetworkChanged));
    }

    /// Arka plandaki bağlantının haberleri; başka sohbetinkiler atlanır.
    pub fn on_update(&self, update: &Update) {
        let (conversation, event) = match update {
            Update::Settled { conversation_id, reason } if reason != "answered" => (Some(conversation_id.as_str()), CallEvent::Settled),
            Update::Call { state } => (state["conversationId"].as_str(), CallEvent::Roster { participants: participants(state) }),
            Update::Signal { signal } => {
                let text = |name: &str| signal[name].as_str().unwrap_or_default().to_owned();
                let event = CallEvent::Signal {
                    from_user: text("fromUserId"),
                    from_session: text("fromSession"),
                    body: signal["signal"].to_string(),
                };
                (signal["conversationId"].as_str(), event)
            }
            _ => return,
        };
        let active = self.active.lock().unwrap();
        let Some(active) = &*active else { return };
        if conversation.is_some_and(|c| c.eq_ignore_ascii_case(&active.conversation)) {
            let _ = active.tx.send(Msg::Event(event));
        }
    }

    pub fn report(&self) -> Vec<LinkReport> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.tell(Msg::Report(tx));
        rx.blocking_recv().unwrap_or_default()
    }

    fn tell(&self, msg: Msg) {
        if let Some(active) = &*self.active.lock().unwrap() {
            let _ = active.tx.send(msg);
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.leave();
    }
}

fn stop(active: Option<Active>) {
    if let Some(active) = active {
        let _ = active.tx.send(Msg::Leave);
        // Kanal, görev bitince kapanır.
        let _ = active.done.recv_timeout(Duration::from_secs(5));
    }
}

#[derive(Clone)]
struct Room {
    conversation: String,
    server: Arc<dyn Server>,
    devices: Arc<dyn Devices>,
    hub: Arc<Hub>,
    notify: Notify,
    state: Arc<Mutex<Value>>,
    tx: UnboundedSender<Msg>,
}

/// Sırayla çalışan ağ işleri: durum bildirimleri birbirini geçmesin.
fn worker<T: Send + 'static>(mut work: impl FnMut(T) + Send + 'static) -> std::sync::mpsc::Sender<T> {
    let (tx, rx) = std::sync::mpsc::channel::<T>();
    std::thread::spawn(move || rx.into_iter().for_each(&mut work));
    tx
}

type Beat = (i64, bool, bool, bool);
type Post = (i64, String, String, String);

struct Capture {
    fanout: Arc<Fanout>,
    run: u64,
    guard: Option<Guard>,
    live: Arc<AtomicBool>,
    sound: bool,
}

impl Drop for Capture {
    fn drop(&mut self) {
        // Aygıt daha açılırken vazgeçildiyse (izin penceresi gibi) açan iş parçacığı buradan anlar.
        self.live.store(false, Ordering::Release);
    }
}

enum After {
    Rejoin { muted: bool },
    Replaced,
    HungUp,
    End,
}

struct Call {
    room: Room,
    session: String,
    core: CallCore,
    started: Instant,
    factory: PeerConnectionFactory,
    audio: std::result::Result<Audio, String>,
    turn: Arc<Mutex<(Value, Instant)>>,
    links: HashMap<i64, Arc<Link>>,
    up: HashSet<i64>,
    captures: [Option<Capture>; 2],
    /// Kapanmakta olan aygıtlar; aynı aygıt kapanmadan yeniden açılmaz.
    closing: [Option<JoinHandle<()>>; 2],
    camera: Option<String>,
    screen: Option<String>,
    with_sound: bool,
    sound: (NativeAudioSource, RtcAudioTrack),
    runs: u64,
    speaking: BTreeSet<String>,
    notice: Option<(u64, String)>,
    notices: u64,
    beats: std::sync::mpsc::Sender<Beat>,
    posts: std::sync::mpsc::Sender<Post>,
    after: Option<After>,
}

fn index(source: Source) -> usize {
    match source {
        Source::Camera => 0,
        Source::Screen => 1,
    }
}

fn kind(source: Source) -> Kind {
    match source {
        Source::Camera => Kind::Camera,
        Source::Screen => Kind::Screen,
    }
}

impl Call {
    fn new(room: Room, session: String, turn: Value, muted: bool) -> Self {
        // Fabrika aramayla birlikte ölür: ayrılınca açık kalan ses akışı olamaz.
        let factory = PeerConnectionFactory::default();
        let audio = room.devices.open_audio(&factory);
        if let Ok(audio) = &audio {
            audio.track.set_enabled(!muted);
        }
        let plain = AudioSourceOptions { echo_cancellation: false, noise_suppression: false, auto_gain_control: false };
        let sound = NativeAudioSource::new(plain, 48_000, 2, 0);
        let sound = (sound.clone(), factory.create_audio_track(SOUND, sound));
        let (beats, posts) = workers(&room, &session);
        let mut call = Self {
            core: CallCore::new(session.clone(), false, muted),
            session,
            started: Instant::now(),
            factory,
            audio,
            turn: Arc::new(Mutex::new((turn, Instant::now()))),
            links: HashMap::new(),
            up: HashSet::new(),
            captures: [None, None],
            closing: [None, None],
            camera: None,
            screen: None,
            with_sound: false,
            sound,
            runs: 0,
            speaking: BTreeSet::new(),
            notice: None,
            notices: 0,
            beats,
            posts,
            after: None,
            room,
        };
        let silent = !call.audio.as_ref().is_ok_and(|a| a.microphone);
        if let Some(code) = call.room.devices.audio_problem().or(silent.then_some("microphone_missing")) {
            call.warn(code);
        }
        call
    }

    fn feed(&mut self, event: CallEvent) {
        let now = self.started.elapsed().as_millis() as i64;
        for action in self.core.handle(event, now) {
            self.act(action);
        }
    }

    fn act(&mut self, action: CallAction) {
        match action {
            CallAction::CreateOffer { link, session } => self.open(link, session, None),
            CallAction::CreateAnswer { link, session, sdp } => self.open(link, session, Some(sdp)),
            CallAction::ApplyAnswer { link, sdp } => {
                let Some(connection) = self.links.get(&link).cloned() else { return };
                let (tx, hub) = (self.room.tx.clone(), self.room.hub.clone());
                tokio::spawn(async move {
                    match connection.accept(&sdp).await {
                        Ok(()) => connection.watch(hub),
                        Err(e) => {
                            eprintln!("arama: bağlantı kurulamadı: {e}");
                            drop(tx.send(Msg::Event(CallEvent::Link { link, state: LinkState::Failed })));
                        }
                    }
                });
            }
            CallAction::CloseLink { link } => {
                self.up.remove(&link);
                if let Some(connection) = self.links.remove(&link) {
                    self.unplug(link);
                    close(connection);
                }
            }
            CallAction::Send { ticket, to_user, to_session, kind, body } => {
                debug_assert!(matches!(kind, SignalKind::Offer | SignalKind::Answer | SignalKind::State));
                let _ = self.posts.send((ticket, to_user, to_session, body));
            }
            CallAction::Beat { ticket, muted, camera, screen } => {
                let _ = self.beats.send((ticket, muted, camera, screen));
                // Bağlantı kurulurken yenilemek geç kalırdı: ilk deneme süresi geçmiş bilgiyi kullanırdı.
                self.freshen_turn();
            }
            CallAction::Start { source } => self.capture(source),
            CallAction::Stop { source } => {
                self.release(source);
                for link in self.links.values() {
                    let _ = link.send(kind(source), None);
                    if source == Source::Screen {
                        let _ = link.send_sound(false);
                    }
                }
            }
            CallAction::Refused { code, source } => {
                if code != "failed" {
                    self.warn(&code);
                } else {
                    self.warn(unavailable(source));
                }
            }
            CallAction::Rejoin { muted } => self.after = Some(After::Rejoin { muted }),
            CallAction::Replaced => self.after = Some(After::Replaced),
            CallAction::HungUp => self.after = Some(After::HungUp),
            CallAction::End => self.after = Some(After::End),
            CallAction::Changed => {
                if let Ok(audio) = &self.audio {
                    audio.track.set_enabled(!self.core.view().muted);
                }
                self.arrange();
            }
        }
    }

    fn open(&mut self, id: i64, session: String, offer: Option<String>) {
        let tx = self.room.tx.clone();
        let failed = move |tx: &UnboundedSender<Msg>| drop(tx.send(Msg::Event(CallEvent::LocalSdpFailed { link: id })));
        let Ok(audio) = &self.audio else { return failed(&tx) };
        let (states, mut changes) = unbounded_channel();
        let servers = ice_servers(&self.turn.lock().unwrap().0);
        let link = match Link::new(&self.factory, servers, &audio.track, &self.sound.1, session, states) {
            Ok(link) => Arc::new(link),
            Err(e) => {
                eprintln!("arama: bağlantı kurulamadı: {}", e.message);
                return failed(&tx);
            }
        };
        self.links.insert(id, link.clone());
        let events = tx.clone();
        tokio::spawn(async move {
            while let Some(state) = changes.recv().await {
                let _ = events.send(Msg::Event(CallEvent::Link { link: id, state }));
            }
        });
        let hub = self.room.hub.clone();
        tokio::spawn(async move {
            let sdp = match offer {
                None => link.offer().await,
                Some(offer) => link.answer(&offer).await.inspect(|_| link.watch(hub)),
            };
            match sdp {
                Ok(sdp) => drop(tx.send(Msg::Event(CallEvent::LocalSdp { link: id, sdp }))),
                Err(e) => {
                    eprintln!("arama: bağlantı kurulamadı: {e}");
                    failed(&tx);
                }
            }
        });
    }

    fn freshen_turn(&self) {
        let (turn, server) = (self.turn.clone(), self.room.server.clone());
        if turn.lock().unwrap().1.elapsed() < TURN_FRESH {
            return;
        }
        tokio::task::spawn_blocking(move || {
            if let Ok(fresh) = server.turn() {
                *turn.lock().unwrap() = (fresh, Instant::now());
            }
        });
    }

    // ───── Kamera ve ekran ─────

    fn capture(&mut self, source: Source) {
        self.runs += 1;
        let run = self.runs;
        let fanout = Fanout::new(self.room.hub.clone(), (SELF.to_owned(), kind(source)));
        self.release(source);
        let before = self.closing[index(source)].take();
        let live = Arc::new(AtomicBool::new(true));
        self.captures[index(source)] = Some(Capture { fanout: fanout.clone(), run, guard: None, live: live.clone(), sound: false });
        self.arrange();
        let (tx, devices) = (self.room.tx.clone(), self.room.devices.clone());
        let ended = tx.clone();
        let sound = (source == Source::Screen && self.with_sound)
            .then(|| SoundSink { source: self.sound.0.clone(), live: live.clone() });
        let sink = Sink { fanout, live, ended: Arc::new(move || drop(ended.send(Msg::CaptureEnded { source, run }))) };
        let chosen = match source {
            Source::Camera => self.camera.clone(),
            Source::Screen => self.screen.clone(),
        };
        self.closing[index(source)] = Some(tokio::spawn(async move {
            if let Some(before) = before {
                let _ = before.await;
            }
            let _ = tokio::task::spawn_blocking(move || {
                let result = match source {
                    _ if !sink.live() => Err(CANCELLED.to_owned()),
                    Source::Camera => devices.start_camera(chosen, sink),
                    Source::Screen => devices.start_screen(chosen, sink),
                };
                let (result, sound) = match (result, sound) {
                    (Ok(screen), Some(sink)) => match devices.start_sound(sink) {
                        Ok(sound) => (Ok(Box::new((sound, screen)) as Guard), Some(true)),
                        Err(e) => {
                            eprintln!("arama: bilgisayarın sesi alınamadı: {e}");
                            (Ok(screen), Some(false))
                        }
                    },
                    (result, _) => (result, None),
                };
                // Alıcı kapandıysa tutamak burada düşer ve aygıt kapanır.
                let _ = tx.send(Msg::Captured { source, run, result, sound });
            })
            .await;
        }));
    }

    /// Kareler hemen kesilir; aygıtın kapanması ayrı iş parçacığında beklenir.
    fn release(&mut self, source: Source) {
        let Some(mut capture) = self.captures[index(source)].take() else { return };
        capture.live.store(false, Ordering::Release);
        if let Some(guard) = capture.guard.take() {
            self.retire(source, guard);
        }
    }

    fn retire(&mut self, source: Source, guard: Guard) {
        let before = self.closing[index(source)].take();
        self.closing[index(source)] = Some(tokio::spawn(async move {
            if let Some(before) = before {
                let _ = before.await;
            }
            let _ = tokio::task::spawn_blocking(move || drop(guard)).await;
        }));
    }

    fn capture_failed(&mut self, source: Source, code: &str) {
        // Seçim penceresini kapatmak hata değildir.
        if code != CANCELLED {
            self.warn(code);
        }
        self.feed(match source {
            Source::Camera => CallEvent::SetCamera { on: false },
            Source::Screen => CallEvent::SetScreen { on: false },
        });
    }

    fn unplug(&self, link: i64) {
        for capture in self.captures.iter().flatten() {
            capture.fanout.set(&link.to_string(), None);
        }
    }

    /// Gönderim planını bağlantılara, görünümü kare deposuna uygular.
    fn arrange(&mut self) {
        let plans = self.core.plan();
        for source in [Source::Camera, Source::Screen] {
            let qualities = qualities(&plans, source);
            for (id, link) in &self.links {
                let capture = self.captures[index(source)].as_ref();
                // Bağlanmadan kare kodlamak boşa işlemci harcar.
                let quality = qualities.get(id).copied().filter(|_| capture.is_some() && self.up.contains(id));
                let target = link.send(kind(source), quality).unwrap_or(None);
                if let Some(capture) = capture {
                    capture.fanout.set(&id.to_string(), target);
                }
            }
        }
        let sound = self.sounding();
        for (id, link) in &self.links {
            let _ = link.send_sound(sound && self.up.contains(id));
        }
        let view = self.core.view();
        let mut keys = HashSet::new();
        for peer in &view.peers {
            for (on, kind) in [(peer.camera, Kind::Camera), (peer.screen, Kind::Screen)] {
                if on {
                    keys.insert((peer.session.clone(), kind));
                }
            }
        }
        for (capture, kind) in self.captures.iter().zip([Kind::Camera, Kind::Screen]) {
            if capture.is_some() {
                keys.insert((SELF.to_owned(), kind));
            }
        }
        self.room.hub.show(keys);
    }

    fn sounding(&self) -> bool {
        self.captures[index(Source::Screen)].as_ref().is_some_and(|c| c.sound)
    }

    // ───── Bildirme ─────

    fn warn(&mut self, code: &str) {
        self.notices += 1;
        self.notice = Some((self.notices, code.to_owned()));
    }

    fn publish(&self) {
        let mut state = describe(&self.room.conversation, &self.session, &self.core.view(), &self.speaking);
        state["sound"] = json!(self.sounding());
        state["notice"] = match &self.notice {
            Some((id, code)) => json!({ "id": id, "code": code }),
            None => Value::Null,
        };
        tell(&self.room, state);
    }

    fn reports(&self) -> impl std::future::Future<Output = Vec<LinkReport>> + Send + 'static {
        let links: Vec<_> =
            self.links.iter().filter(|(id, _)| self.up.contains(id)).map(|(_, link)| link.clone()).collect();
        async move {
            let mut reports = Vec::new();
            for link in links {
                reports.push(report(link.session.clone(), link.stats().await).0);
            }
            reports
        }
    }

    /// Yakalama hemen durur; bağlantıların kapanması arka planda biter.
    fn shut(&mut self) {
        self.release(Source::Camera);
        self.release(Source::Screen);
        for (_, link) in self.links.drain() {
            close(link);
        }
        self.up.clear();
        self.room.hub.show(HashSet::new());
    }
}

fn workers(room: &Room, session: &str) -> (std::sync::mpsc::Sender<Beat>, std::sync::mpsc::Sender<Post>) {
    let (server, tx, own) = (room.server.clone(), room.tx.clone(), session.to_owned());
    let beats = worker(move |(ticket, muted, camera, screen): Beat| {
        let event = match server.beat(&own, muted, camera, screen) {
            BeatReply::Ok(participants) => CallEvent::BeatOk { ticket, participants },
            BeatReply::Refused(code) => CallEvent::BeatRefused { ticket, code },
            BeatReply::Gone => CallEvent::BeatGone { ticket },
            BeatReply::Failed => CallEvent::BeatFailed { ticket },
        };
        let _ = tx.send(Msg::Event(event));
    });
    let (server, tx, own) = (room.server.clone(), room.tx.clone(), session.to_owned());
    let posts = worker(move |(ticket, user, to, body): Post| {
        let body = serde_json::from_str(&body).unwrap_or_default();
        let outcome = server.send(&own, &user, &to, &body);
        let _ = tx.send(Msg::Event(CallEvent::SendDone { ticket, outcome }));
    });
    (beats, posts)
}

fn close(link: Arc<Link>) {
    tokio::task::spawn_blocking(move || link.close());
}

fn describe(conversation: &str, session: &str, view: &CallView, speaking: &BTreeSet<String>) -> Value {
    let mut state = json!(view);
    state["conversationId"] = json!(conversation);
    state["session"] = json!(session);
    state["status"] = json!("on");
    state["speaking"] = json!(speaking.contains(SELF));
    for peer in state["peers"].as_array_mut().into_iter().flatten() {
        let talks = peer["session"].as_str().is_some_and(|s| speaking.contains(s));
        peer["speaking"] = json!(talks);
    }
    state
}

fn tell(room: &Room, state: Value) {
    let mut last = room.state.lock().unwrap();
    if *last != state {
        *last = state.clone();
        drop(last);
        (room.notify)(state);
    }
}

/// Bağlantı başına görüntü boyu. Büyük isteyenler arttıkça herkesin büyüğü küçülür.
fn qualities(plans: &[SendPlan], source: Source) -> HashMap<i64, Quality> {
    let of = |plan: &SendPlan| match source {
        Source::Camera => plan.camera.clone(),
        Source::Screen => plan.screen.clone(),
    };
    let large = |scale: f64| scale <= 1.0;
    let watchers = plans.iter().filter_map(of).filter(|e| large(e.scale_down)).count();
    plans
        .iter()
        .filter_map(|plan| {
            let encoding = of(plan)?;
            let quality = match source {
                Source::Screen => Quality::screen(watchers),
                Source::Camera if large(encoding.scale_down) => Quality::large(watchers),
                Source::Camera => Quality::SMALL,
            };
            Some((plan.link, quality))
        })
        .collect()
}

/// İkinci değer kendi mikrofonumuzun düzeyi.
fn report(session: String, stats: Vec<RtcStats>) -> (LinkReport, f64) {
    let mut out = LinkReport { session, ..Default::default() };
    let mut own = 0.0;
    let mut candidates = HashMap::new();
    for entry in stats {
        match entry {
            RtcStats::InboundRtp(s) if s.inbound.mid == "3" => out.sound_energy = s.inbound.total_audio_energy,
            RtcStats::InboundRtp(s) if s.stream.kind == "audio" => {
                out.audio_level = s.inbound.audio_level;
                out.audio_energy = s.inbound.total_audio_energy;
            }
            RtcStats::InboundRtp(s) if s.inbound.mid == "1" => {
                (out.camera_frames, out.camera_width) = (s.inbound.frames_decoded, s.inbound.frame_width);
            }
            RtcStats::InboundRtp(s) if s.inbound.mid == "2" => {
                (out.screen_frames, out.screen_width) = (s.inbound.frames_decoded, s.inbound.frame_width);
            }
            RtcStats::OutboundRtp(s) if s.stream.kind == "video" => {
                match s.outbound.mid.as_str() {
                    "1" => out.sent_camera_width = s.outbound.frame_width,
                    _ => out.sent_screen_width = s.outbound.frame_width,
                }
                out.sent_frames += s.outbound.frames_encoded;
                if !s.outbound.encoder_implementation.is_empty() {
                    out.encoder = s.outbound.encoder_implementation;
                }
            }
            RtcStats::LocalCandidate(s) => {
                let kind = s.local_candidate.candidate_type.map(|k| format!("{k:?}").to_lowercase());
                candidates.insert(s.rtc.id, kind.unwrap_or_default());
            }
            RtcStats::MediaSource(s) if s.source.kind == "audio" && s.source.track_identifier != SOUND => own = s.audio.audio_level,
            RtcStats::CandidatePair(s) if s.candidate_pair.nominated => {
                out.round_trip_ms = s.candidate_pair.current_round_trip_time * 1000.0;
                out.route = s.candidate_pair.local_candidate_id;
            }
            _ => {}
        }
    }
    out.route = candidates.remove(&out.route).unwrap_or_default();
    (out, own)
}

async fn run(mut call: Call, mut rx: UnboundedReceiver<Msg>) {
    let (levels, mut heard) = unbounded_channel::<BTreeSet<String>>();
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut listen = tokio::time::interval(LEVELS);
    listen.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut look = tokio::time::interval(ROUTE);
    look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut route = Route::new();
    loop {
        tokio::select! {
            msg = rx.recv() => match msg {
                None | Some(Msg::Leave) => break,
                Some(msg) => take(&mut call, msg),
            },
            _ = tick.tick() => call.feed(CallEvent::Tick),
            _ = look.tick() => if route.moved() {
                call.feed(CallEvent::NetworkChanged);
            },
            _ = listen.tick() => {
                let links: Vec<_> = call.links.iter().filter(|(id, _)| call.up.contains(id)).map(|(_, l)| l.clone()).collect();
                let levels = levels.clone();
                tokio::spawn(async move {
                    let mut speaking = BTreeSet::new();
                    for link in links {
                        let (report, own) = report(link.session.clone(), link.stats().await);
                        if report.audio_level > SPEAKING {
                            speaking.insert(report.session);
                        }
                        if own > SPEAKING {
                            speaking.insert(SELF.to_owned());
                        }
                    }
                    let _ = levels.send(speaking);
                });
            }
            Some(speaking) = heard.recv() => {
                call.speaking = speaking;
                if call.core.view().muted {
                    call.speaking.remove(SELF);
                }
                if call.links.values().filter(|l| l.resized()).count() > 0 {
                    call.arrange();
                }
            }
        }
        match call.after.take() {
            None => {}
            Some(After::Replaced) => {
                call.warn("replaced");
                break;
            }
            Some(After::HungUp) => break,
            Some(After::End) => {
                call.warn("ended");
                break;
            }
            Some(After::Rejoin { muted }) => match rejoin(&mut call, &mut rx, muted).await {
                true => {}
                false => break,
            },
        }
        call.publish();
    }
    finish(call).await;
}

fn take(call: &mut Call, msg: Msg) {
    match msg {
        Msg::Event(CallEvent::Link { link, state }) => {
            // Kopukluk kısaysa kodlayıcıya dokunulmaz; tam kopunca bağlantı zaten yenilenir.
            if state == LinkState::Connected && call.links.contains_key(&link) {
                call.up.insert(link);
            }
            call.feed(CallEvent::Link { link, state });
            call.arrange();
        }
        Msg::Event(event) => call.feed(event),
        Msg::Camera { on, device } => {
            let changed = device.is_some() && device != call.camera;
            if device.is_some() {
                call.camera = device;
            }
            if on && changed && call.captures[0].is_some() {
                call.capture(Source::Camera);
            }
            call.feed(CallEvent::SetCamera { on });
        }
        Msg::Screen { source, sound } => {
            (call.screen, call.with_sound) = (source, sound);
            if call.captures[1].is_some() {
                call.capture(Source::Screen);
            }
            call.feed(CallEvent::SetScreen { on: true });
        }
        Msg::Captured { source, run, result, sound } => {
            // Bu arada kapatıldıysa tutamak düşer, aygıt kapanır.
            let current = call.captures[index(source)].as_mut().filter(|c| c.run == run);
            match (result, current) {
                (Ok(guard), Some(capture)) => {
                    capture.guard = Some(guard);
                    capture.sound = sound == Some(true);
                    if sound == Some(false) {
                        call.warn("sound_unavailable");
                    }
                    call.arrange();
                }
                (Ok(guard), None) => call.retire(source, guard),
                (Err(code), Some(_)) => {
                    // Ayrıntı yalnızca kayda; pencere bilinen kodlara göre konuşur.
                    if code != CANCELLED {
                        eprintln!("arama: {source:?} açılamadı: {code}");
                    }
                    call.capture_failed(source, if code == CANCELLED { CANCELLED } else { unavailable(source) })
                }
                (Err(_), None) => {}
            }
        }
        Msg::CaptureEnded { source, run } => {
            if call.captures[index(source)].as_ref().is_some_and(|c| c.run == run) {
                let code = match source {
                    Source::Camera => "camera_lost",
                    Source::Screen => "screen_ended",
                };
                call.capture_failed(source, code);
            }
        }
        Msg::Report(reply) => {
            let reports = call.reports();
            tokio::spawn(async move { drop(reply.send(reports.await)) });
        }
        Msg::Leave => {}
    }
}

fn unavailable(source: Source) -> &'static str {
    match source {
        Source::Camera => "camera_unavailable",
        Source::Screen => "screen_unavailable",
    }
}

/// Sunucu bizi düşürdüyse yeni oturumla geri dönülür. Kamera ve ekran kapalı başlar.
async fn rejoin(call: &mut Call, rx: &mut UnboundedReceiver<Msg>, mut muted: bool) -> bool {
    call.shut();
    let old = std::mem::replace(&mut call.session, uuid::Uuid::new_v4().to_string());
    call.core = CallCore::new(call.session.clone(), false, muted);
    (call.beats, call.posts) = workers(&call.room, &call.session);
    call.speaking.clear();
    let mut state = describe(&call.room.conversation, &call.session, &call.core.view(), &call.speaking);
    state["status"] = json!("rejoining");
    tell(&call.room, state);

    let mut waiting = Vec::new();
    for attempt in 0..REJOIN_TRIES {
        let (server, session, old) = (call.room.server.clone(), call.session.clone(), old.clone());
        let mut job = tokio::task::spawn_blocking(move || {
            if attempt == 0 {
                server.leave(&old);
            }
            server.join(&session)
        });
        let result = loop {
            tokio::select! {
                result = &mut job => break result.unwrap_or(Err(Error::Network)),
                msg = rx.recv() => match msg {
                    None | Some(Msg::Leave) => return false,
                    Some(msg) => keep(call, msg, &mut muted, &mut waiting),
                },
            }
        };
        match result {
            Ok(participants) => {
                call.feed(CallEvent::Joined { participants });
                for event in waiting {
                    call.feed(event);
                }
                call.feed(CallEvent::SetMuted { muted });
                return true;
            }
            Err(Error::Network) => {}
            Err(Error::Refused(code, _)) if code >= 500 || code == 429 => {}
            Err(_) => break,
        }
        let wait = tokio::time::sleep(REJOIN_WAIT);
        tokio::pin!(wait);
        loop {
            tokio::select! {
                () = &mut wait => break,
                msg = rx.recv() => match msg {
                    None | Some(Msg::Leave) => return false,
                    Some(msg) => keep(call, msg, &mut muted, &mut waiting),
                },
            }
        }
    }
    call.warn("ended");
    false
}

/// Yeniden katılırken gelenlerden yeni oturumda işe yarayacak olanlar.
fn keep(call: &mut Call, msg: Msg, muted: &mut bool, waiting: &mut Vec<CallEvent>) {
    match msg {
        Msg::Event(CallEvent::SetMuted { muted: now }) => *muted = now,
        Msg::Event(event @ (CallEvent::Signal { .. } | CallEvent::Roster { .. })) => waiting.push(event),
        Msg::Captured { source, result: Ok(guard), .. } => call.retire(source, guard),
        // Eski oturumun sonuçları ve o sırada basılan kamera düğmesi geçersizdir.
        _ => {}
    }
}

async fn finish(mut call: Call) {
    call.shut();
    for closing in call.closing.iter_mut().filter_map(Option::take) {
        let _ = tokio::time::timeout(Duration::from_secs(2), closing).await;
    }
    let notice = call.notice.take().filter(|(_, code)| code == "ended" || code == "replaced");
    let (room, session) = (call.room.clone(), call.session.clone());
    // Ses aygıtı, fabrikanın bütün iş parçacıkları durmadan bırakılmaz.
    let _ = Handle::current().spawn_blocking(move || drop(call)).await;
    let state = match notice {
        Some((_, code)) => json!({ "status": code, "conversationId": room.conversation }),
        None => Value::Null,
    };
    tell(&room, state);
    std::thread::spawn(move || room.server.leave(&session));
}
