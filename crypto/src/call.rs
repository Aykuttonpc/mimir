//! Grup aramasının ortak karar katmanı (ADR-027): kime ne zaman bağlanılacağı, hangi sinyalin
//! kabul edileceği ve kamera/ekran izninin sırası. Ağ, ses ve görüntü burada yoktur;
//! olay girer, yapılacak iş çıkar. Böylece PC, Android ve iPhone aynı kurallarla davranır.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const VERSION: u64 = 3;
/// Sunucu bu sınırı uygular; istemci yine de sahte katılımcı yığılmasına izin vermez.
const MAX_OTHERS: usize = 7;
/// Zarf base64 ile üçte bir büyür; sunucu 64.000 karakterden uzununu almaz.
const MAX_SDP: usize = 40_000;

const BEAT_MS: i64 = 15_000;
const BEAT_RETRY_MS: i64 = 5_000;
const NO_ANSWER_MS: i64 = 15_000;
const SEND_RETRY_MS: i64 = 8_000;
const FIRST_OFFER_WAIT_MS: i64 = 10_000;
const PROVISIONAL_MS: i64 = 10_000;
const WANT_DEBOUNCE_MS: i64 = 300;
const STATE_RETRY_MS: i64 = 2_000;
const NETWORK_RETRY_MS: i64 = 200;
const GIVE_UP_MS: i64 = 120_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct Participant {
    pub user_id: String,
    #[serde(default)]
    pub username: String,
    pub session_id: String,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub camera: bool,
    #[serde(default)]
    pub screen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum LinkState {
    Connected,
    Disconnected,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum SignalKind {
    Offer,
    Answer,
    State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum SendOutcome {
    Sent,
    NeedsApproval,
    Failed,
}

/// Ekranda ne kadar görüntü çizildiği; çizilmeyen görüntü karşıdan istenmez.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum Showing {
    Hidden,
    /// Küçük pencere: yalnızca öne çıkan görüntü.
    StageOnly,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Camera,
    Screen,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Enum)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum CallEvent {
    /// Katılma isteğinin yanıtı: içeridekilere teklif gönderilir.
    Joined { participants: Vec<Participant> },
    /// Sunucunun yayınladığı güncel liste.
    Roster { participants: Vec<Participant> },
    /// Zarfı açılmış ve oturumları doğrulanmış sinyalin gövdesi.
    Signal { from_user: String, from_session: String, body: String },
    LocalSdp { link: i64, sdp: String },
    LocalSdpFailed { link: i64 },
    Link { link: i64, state: LinkState },
    SendDone { ticket: i64, outcome: SendOutcome },
    /// Her `Beat` eylemi bu dört sonuçtan biriyle kapanmalı; kapanmadan yenisi istenmez.
    BeatOk { ticket: i64, participants: Vec<Participant> },
    /// Kira yenilendi ama kamera ya da ekran yeri yok (409); ya da `replaced`: hesap aramaya
    /// başka cihazdan girmiş, `ended`: birebir arama kapanmış (ikisi de 404 gövdesindeki `error`).
    BeatRefused { ticket: i64, code: String },
    BeatFailed { ticket: i64 },
    /// Sunucu bu oturumu artık tanımıyor (404).
    BeatGone { ticket: i64 },
    SetMuted { muted: bool },
    SetCamera { on: bool },
    SetScreen { on: bool },
    /// `pinned`: büyütülen kişinin oturumu.
    SetShowing { showing: Showing, pinned: Option<String> },
    /// Sunucu birebir aramanın bittiğini bildirdi.
    Settled,
    NetworkChanged,
    Tick,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Enum)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum CallAction {
    CreateOffer { link: i64, session: String },
    CreateAnswer { link: i64, session: String, sdp: String },
    ApplyAnswer { link: i64, sdp: String },
    CloseLink { link: i64 },
    Send { ticket: i64, to_user: String, to_session: String, kind: SignalKind, body: String },
    Beat { ticket: i64, muted: bool, camera: bool, screen: bool },
    /// Yer ayrıldı; yakalama ancak şimdi başlar.
    Start { source: Source },
    Stop { source: Source },
    /// `code`: camera_full, screen_busy ya da failed.
    Refused { source: Source, code: String },
    /// Bu nesne biter; yeni oturumla yeniden katılınır. Kamera ve ekran kapalı başlar.
    Rejoin { muted: bool },
    /// Aynı hesap aramaya başka cihazdan girdi; geri dönülürse iki cihaz birbirini atıp durur.
    Replaced,
    /// Sunucuya uzun süredir ulaşılamıyor ve kimseyle bağlantı yok.
    End,
    /// Birebir arama kapandı. Yeniden katılmak karşıdakini baştan çaldırır.
    HungUp,
    /// Görünüm ya da gönderim planı değişti.
    Changed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum PeerStatus {
    Connecting,
    Connected,
    Reconnecting,
    /// Kişinin cihazı değişmiş; güvenlik kodu onaylanmadan bağlanılmaz.
    NeedsApproval,
    /// Karşı taraf bu sürümle konuşamayan eski bir uygulama kullanıyor.
    Outdated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct PeerView {
    pub user_id: String,
    pub username: String,
    pub session: String,
    pub link: Option<i64>,
    pub status: PeerStatus,
    pub muted: bool,
    pub camera: bool,
    pub screen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct Stage {
    pub session: String,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CallView {
    pub muted: bool,
    pub camera: bool,
    pub screen: bool,
    /// Sunucudan yer bekleniyor.
    pub camera_pending: bool,
    pub screen_pending: bool,
    pub peers: Vec<PeerView>,
    /// Büyük gösterilecek görüntü; yoksa eşit kutular çizilir.
    pub stage: Option<Stage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct Encoding {
    pub scale_down: f64,
    pub fps: i32,
    pub min_kbps: i32,
    pub max_kbps: i32,
}

/// Bir bağlantıya şu an ne gönderileceği. Boşsa kodlayıcı durur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct SendPlan {
    pub link: i64,
    pub camera: Option<Encoding>,
    pub screen: Option<Encoding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Media {
    muted: bool,
    camera: bool,
    screen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum CameraWant {
    None,
    Small,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Want {
    camera: CameraWant,
    screen: bool,
}

const DEFAULT_WANT: Want = Want { camera: CameraWant::Small, screen: true };

#[derive(Debug, PartialEq, Eq)]
enum Phase {
    Gathering,
    /// Teklif gitti, cevap bekleniyor.
    Offered,
    Settled,
}

struct Link {
    id: i64,
    /// Teklifin kimliği; cevap yalnızca bununla eşleşirse kabul edilir.
    n: String,
    offered: bool,
    phase: Phase,
    up: bool,
}

struct Peer {
    info: Participant,
    listed: bool,
    since: i64,
    link: Option<Link>,
    was_up: bool,
    retry_at: Option<i64>,
    needs_approval: bool,
    outdated: bool,
    /// Karşı tarafın şifreli bildirdiği durum; sunucunun listesine tek başına güvenilmez.
    known: Option<Media>,
    seen: u64,
    wants: Want,
    our_want: Want,
    want_at: i64,
    sent: Option<(Media, Want)>,
    state_retry_at: i64,
    state_ticket: Option<i64>,
}

struct Beat {
    ticket: i64,
    camera: bool,
    screen: bool,
}

struct Pending {
    session: String,
    link: Option<i64>,
    kind: SignalKind,
    state: (Media, Want),
}

struct Core {
    session: String,
    phone: bool,
    media: Media,
    ask_camera: bool,
    ask_screen: bool,
    joined: bool,
    dead: bool,
    /// Kendi kullanıcı kimliğimiz; oturumumuzu listede gördüğümüzde öğrenilir.
    user: Option<String>,
    replaced: bool,
    showing: Showing,
    pinned: Option<String>,
    peers: BTreeMap<String, Peer>,
    pending: BTreeMap<i64, Pending>,
    beat: Option<Beat>,
    beat_again: bool,
    beat_at: i64,
    last_contact: i64,
    next_id: i64,
    seq: u64,
    out: Vec<CallAction>,
}

/// Tek bir arama oturumu. Yeniden katılınca yenisi kurulur.
#[derive(uniffi::Object)]
pub struct CallCore(Mutex<Core>);

#[uniffi::export]
impl CallCore {
    #[uniffi::constructor]
    pub fn new(session: String, phone: bool, muted: bool) -> Self {
        CallCore(Mutex::new(Core {
            session: norm(&session),
            phone,
            media: Media { muted, ..Media::default() },
            ask_camera: false,
            ask_screen: false,
            joined: false,
            dead: false,
            user: None,
            replaced: false,
            showing: Showing::Full,
            pinned: None,
            peers: BTreeMap::new(),
            pending: BTreeMap::new(),
            beat: None,
            beat_again: false,
            beat_at: 0,
            last_contact: 0,
            next_id: 1,
            seq: 0,
            out: Vec::new(),
        }))
    }

    /// `now_ms` geri gitmeyen bir saatten verilmeli.
    pub fn handle(&self, event: CallEvent, now_ms: i64) -> Vec<CallAction> {
        let mut core = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if core.dead {
            return Vec::new();
        }
        let before = (core.view(), core.plan());
        core.step(event, now_ms);
        if !core.dead {
            core.settle(now_ms);
            if (core.view(), core.plan()) != before {
                core.out.push(CallAction::Changed);
            }
        }
        std::mem::take(&mut core.out)
    }

    pub fn view(&self) -> CallView {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).view()
    }

    pub fn plan(&self) -> Vec<SendPlan> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).plan()
    }
}

fn norm(id: &str) -> String {
    id.trim().to_ascii_lowercase()
}

impl Core {
    fn step(&mut self, event: CallEvent, now: i64) {
        match event {
            CallEvent::Joined { participants } => {
                self.joined = true;
                self.last_contact = now;
                self.beat_at = now + BEAT_MS;
                self.roster(participants, now);
                let fresh: Vec<String> =
                    self.peers.iter().filter(|(_, p)| p.link.is_none()).map(|(s, _)| s.clone()).collect();
                for session in fresh {
                    self.offer(&session);
                }
            }
            CallEvent::Roster { participants } => self.roster(participants, now),
            CallEvent::Signal { from_user, from_session, body } => self.signal(&from_user, &from_session, &body, now),
            CallEvent::LocalSdp { link, sdp } => self.local_sdp(link, sdp, now),
            CallEvent::LocalSdpFailed { link } => {
                if let Some(peer) = self.by_link(link) {
                    peer.retry_at = Some(now + SEND_RETRY_MS);
                }
            }
            CallEvent::Link { link, state } => self.link_state(link, state, now),
            CallEvent::SendDone { ticket, outcome } => self.send_done(ticket, outcome, now),
            CallEvent::BeatOk { ticket, participants } => {
                let Some(beat) = self.take_beat(ticket) else { return };
                self.last_contact = now;
                if beat.camera && self.ask_camera {
                    self.ask_camera = false;
                    self.media.camera = true;
                    self.out.push(CallAction::Start { source: Source::Camera });
                }
                if beat.screen && self.ask_screen {
                    self.ask_screen = false;
                    self.media.screen = true;
                    self.out.push(CallAction::Start { source: Source::Screen });
                }
                self.roster(participants, now);
            }
            CallEvent::BeatRefused { ticket, code } => {
                if self.take_beat(ticket).is_none() {
                    return;
                }
                if code == "replaced" {
                    return self.finish(CallAction::Replaced);
                }
                if code == "ended" {
                    return self.finish(CallAction::HungUp);
                }
                self.last_contact = now;
                let changed = match code.as_str() {
                    "camera_full" => self.refuse(Source::Camera, &code),
                    "screen_busy" => self.refuse(Source::Screen, &code),
                    _ => self.refuse(Source::Camera, "failed") | self.refuse(Source::Screen, "failed"),
                };
                // Yanıt tek nedeni söyler; öteki istek ve gerçek durum yeniden bildirilir.
                self.beat_again |= changed;
            }
            CallEvent::BeatFailed { ticket } => {
                let Some(beat) = self.take_beat(ticket) else { return };
                // Bağlantı dakikalar sonra gelince kamera kendiliğinden açılmasın.
                if beat.camera && self.ask_camera {
                    self.refuse(Source::Camera, "failed");
                }
                if beat.screen && self.ask_screen {
                    self.refuse(Source::Screen, "failed");
                }
                self.beat_again = false;
                self.beat_at = now + BEAT_RETRY_MS;
                let alone = !self.peers.values().any(|p| p.link.as_ref().is_some_and(|l| l.up));
                if alone && now - self.last_contact > GIVE_UP_MS {
                    self.finish(CallAction::End);
                }
            }
            CallEvent::BeatGone { ticket } => {
                if self.take_beat(ticket).is_some() {
                    let muted = self.media.muted;
                    self.finish(if self.replaced { CallAction::Replaced } else { CallAction::Rejoin { muted } });
                }
            }
            CallEvent::SetMuted { muted } => {
                if self.media.muted != muted {
                    self.media.muted = muted;
                    self.beat_again = true;
                }
            }
            CallEvent::SetCamera { on } => self.ask(Source::Camera, on),
            CallEvent::SetScreen { on } => self.ask(Source::Screen, on),
            CallEvent::SetShowing { showing, pinned } => {
                self.showing = showing;
                self.pinned = pinned.map(|p| norm(&p));
            }
            // Geç gelen haber yeni aramayı kapatmasın: kararı yenilemenin yanıtı verir.
            CallEvent::Settled => self.beat_again = true,
            CallEvent::NetworkChanged => {
                for peer in self.peers.values_mut() {
                    if let Some(link) = &mut peer.link {
                        // Eski adresler artık geçersiz; kopmayı beklemek sesi saniyelerce keserdi.
                        link.up = false;
                        peer.retry_at = Some(now + NETWORK_RETRY_MS);
                    }
                }
                self.beat_again = true;
            }
            CallEvent::Tick => {}
        }
    }

    /// Her olaydan sonra süresi gelen işler.
    fn settle(&mut self, now: i64) {
        self.aim(now);
        let due: Vec<String> = self
            .peers
            .iter()
            .filter(|(_, p)| p.retry_at.is_some_and(|at| at <= now) && !p.link.as_ref().is_some_and(|l| l.up))
            .map(|(s, _)| s.clone())
            .collect();
        for session in due {
            self.offer(&session);
        }
        self.tell(now);
        // Aynı anda tek istek: geç varan eski istek yenisinin aldığı yeri geri bırakırdı.
        if self.joined && self.beat.is_none() && (self.beat_again || self.beat_at <= now) {
            self.beat_again = false;
            self.beat_at = now + BEAT_MS;
            let ticket = self.id();
            let camera = self.media.camera || self.ask_camera;
            let screen = self.media.screen || self.ask_screen;
            self.beat = Some(Beat { ticket, camera: self.ask_camera, screen: self.ask_screen });
            self.out.push(CallAction::Beat { ticket, muted: self.media.muted, camera, screen });
        }
    }

    fn finish(&mut self, last: CallAction) {
        for source in [Source::Camera, Source::Screen] {
            *self.asked(source) = false;
            if std::mem::take(self.flag(source)) {
                self.out.push(CallAction::Stop { source });
            }
        }
        for peer in self.peers.values_mut() {
            if let Some(link) = peer.link.take() {
                self.out.push(CallAction::CloseLink { link: link.id });
            }
        }
        self.dead = true;
        self.out.push(last);
    }

    fn id(&mut self) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn by_link(&mut self, id: i64) -> Option<&mut Peer> {
        self.peers.values_mut().find(|p| p.link.as_ref().is_some_and(|l| l.id == id))
    }

    fn take_beat(&mut self, ticket: i64) -> Option<Beat> {
        self.beat.take_if(|b| b.ticket == ticket)
    }

    // ───── Kamera ve ekran izni ─────

    fn flag(&mut self, source: Source) -> &mut bool {
        match source {
            Source::Camera => &mut self.media.camera,
            Source::Screen => &mut self.media.screen,
        }
    }

    fn asked(&mut self, source: Source) -> &mut bool {
        match source {
            Source::Camera => &mut self.ask_camera,
            Source::Screen => &mut self.ask_screen,
        }
    }

    fn ask(&mut self, source: Source, on: bool) {
        if on {
            if !*self.flag(source) && !*self.asked(source) {
                *self.asked(source) = true;
                self.beat_again = true;
            }
        } else if self.shut(source) {
            self.beat_again = true;
        }
    }

    /// Kapatmak ağı beklemez.
    fn shut(&mut self, source: Source) -> bool {
        let waiting = std::mem::take(self.asked(source));
        let running = std::mem::take(self.flag(source));
        if running {
            self.out.push(CallAction::Stop { source });
        }
        waiting || running
    }

    fn refuse(&mut self, source: Source, code: &str) -> bool {
        let changed = self.shut(source);
        if changed {
            self.out.push(CallAction::Refused { source, code: code.to_owned() });
        }
        changed
    }

    // ───── Katılımcılar ─────

    fn roster(&mut self, participants: Vec<Participant>, now: i64) {
        // Haber, katılma yanıtından önce de gelebilir; listede biz yoksak eskidir.
        let Some(me) = participants.iter().find(|p| norm(&p.session_id) == self.session) else {
            // Eski liste de böyle görünebilir; kararı sunucunun yenilemeye vereceği yanıt verir.
            if self.user.as_ref().is_some_and(|me| participants.iter().any(|p| norm(&p.user_id) == *me)) {
                self.replaced = true;
                self.beat_again = true;
            }
            return;
        };
        self.user = Some(norm(&me.user_id));
        self.replaced = false;
        let mut listed: BTreeMap<String, Participant> = BTreeMap::new();
        for p in participants {
            let session = norm(&p.session_id);
            if session != self.session && listed.len() < MAX_OTHERS {
                listed.insert(session, p);
            }
        }
        let gone: Vec<String> = self
            .peers
            .iter()
            .filter(|(s, p)| match listed.get(*s) {
                Some(info) => norm(&info.user_id) != norm(&p.info.user_id),
                None => p.listed || now - p.since > PROVISIONAL_MS,
            })
            .map(|(s, _)| s.clone())
            .collect();
        for session in gone {
            self.drop_peer(&session);
        }
        for (session, info) in listed {
            match self.peers.get_mut(&session) {
                Some(peer) => {
                    peer.info = info;
                    peer.listed = true;
                }
                None => {
                    // Yeni giren bize teklif gönderir; gelmezse biz göndeririz.
                    let mut peer = Peer::new(info, true, now);
                    peer.retry_at = Some(now + FIRST_OFFER_WAIT_MS);
                    self.peers.insert(session, peer);
                }
            }
        }
    }

    fn drop_peer(&mut self, session: &str) {
        if let Some(Peer { link: Some(link), .. }) = self.peers.remove(session) {
            self.out.push(CallAction::CloseLink { link: link.id });
        }
    }

    // ───── Bağlantı kurma ─────

    fn replace_link(&mut self, session: &str, offered: bool, n: Option<String>) -> Option<i64> {
        let id = self.id();
        let n = n.unwrap_or_else(|| format!("{}-{id}", self.session));
        let peer = self.peers.get_mut(session)?;
        peer.retry_at = None;
        let old = peer.link.replace(Link { id, n, offered, phase: Phase::Gathering, up: false });
        if let Some(old) = old {
            self.out.push(CallAction::CloseLink { link: old.id });
        }
        Some(id)
    }

    fn offer(&mut self, session: &str) {
        if let Some(link) = self.replace_link(session, true, None) {
            self.out.push(CallAction::CreateOffer { link, session: session.to_owned() });
        }
    }

    fn local_sdp(&mut self, id: i64, sdp: String, now: i64) {
        let media = self.media;
        let Some(peer) = self.by_link(id) else { return };
        let link = peer.link.as_mut().unwrap();
        if link.phase != Phase::Gathering {
            return;
        }
        if !sdp_is_sound(&sdp) {
            peer.retry_at = Some(now + SEND_RETRY_MS);
            return;
        }
        let kind = if link.offered { SignalKind::Offer } else { SignalKind::Answer };
        link.phase = if link.offered { Phase::Offered } else { Phase::Settled };
        let body = json!({ "type": kind, "v": VERSION, "sdp": sdp, "n": link.n });
        peer.retry_at = Some(now + NO_ANSWER_MS);
        let state = (media, peer.our_want);
        let session = norm(&peer.info.session_id);
        self.send(&session, Some(id), kind, state, body);
    }

    fn send(&mut self, session: &str, link: Option<i64>, kind: SignalKind, state: (Media, Want), mut body: Value) -> i64 {
        self.seq += 1;
        let (media, want) = state;
        let fields = json!({
            "type": "state", "v": VERSION, "seq": self.seq,
            "muted": media.muted, "camera": media.camera, "screen": media.screen,
            "want": { "camera": want.camera, "screen": want.screen },
        });
        if kind == SignalKind::State {
            body = fields;
        } else {
            body["state"] = fields;
        }
        let ticket = self.id();
        let info = &self.peers[session].info;
        self.out.push(CallAction::Send {
            ticket,
            to_user: info.user_id.clone(),
            to_session: info.session_id.clone(),
            kind,
            body: body.to_string(),
        });
        self.pending.insert(ticket, Pending { session: session.to_owned(), link, kind, state });
        ticket
    }

    fn send_done(&mut self, ticket: i64, outcome: SendOutcome, now: i64) {
        let Some(done) = self.pending.remove(&ticket) else { return };
        let Some(peer) = self.peers.get_mut(&done.session) else { return };
        if done.kind == SignalKind::State {
            if peer.state_ticket == Some(ticket) {
                peer.state_ticket = None;
            }
            match outcome {
                SendOutcome::Sent => peer.sent = Some(done.state),
                _ => peer.state_retry_at = now + STATE_RETRY_MS,
            }
            return;
        }
        // Bu arada yeni bir bağlantı başladıysa eskisinin sonucu önemsizdir.
        if peer.link.as_ref().map(|l| l.id) != done.link {
            return;
        }
        match outcome {
            SendOutcome::Sent => {
                peer.needs_approval = false;
                peer.sent = Some(done.state);
            }
            _ => {
                peer.needs_approval = outcome == SendOutcome::NeedsApproval;
                peer.retry_at = Some(now + SEND_RETRY_MS);
            }
        }
    }

    fn link_state(&mut self, id: i64, state: LinkState, now: i64) {
        let Some(peer) = self.by_link(id) else { return };
        let link = peer.link.as_mut().unwrap();
        link.up = state == LinkState::Connected;
        // Teklifi veren önce davranır; öteki, ondan haber gelmezse devreye girer.
        peer.retry_at = match (state, link.offered) {
            (LinkState::Connected, _) => None,
            (LinkState::Disconnected, true) => Some(now + 5_000),
            (LinkState::Disconnected, false) => Some(now + 8_000),
            (LinkState::Failed, true) => Some(now + 500),
            (LinkState::Failed, false) => Some(now + 3_000),
        };
        peer.was_up |= state == LinkState::Connected;
    }

    fn signal(&mut self, from_user: &str, from_session: &str, body: &str, now: i64) {
        let session = norm(from_session);
        if session == self.session {
            return;
        }
        let Ok(body) = serde_json::from_str::<Value>(body) else { return };
        if self.peers.get(&session).is_some_and(|p| norm(&p.info.user_id) != norm(from_user)) {
            return;
        }
        if body["v"].as_u64() != Some(VERSION) {
            if let Some(peer) = self.peers.get_mut(&session) {
                peer.outdated = body["v"].as_u64().unwrap_or(0) < VERSION;
            }
            return;
        }
        match body["type"].as_str() {
            Some("offer") => self.remote_offer(from_user, from_session, &session, &body, now),
            Some("answer") => self.remote_answer(&session, &body),
            Some("state") => {
                if let Some(peer) = self.peers.get_mut(&session) {
                    peer.learn(&body);
                }
            }
            _ => {}
        }
    }

    fn remote_offer(&mut self, user: &str, session_id: &str, session: &str, body: &Value, now: i64) {
        let (Some(sdp), Some(n)) = (body["sdp"].as_str(), body["n"].as_str()) else { return };
        if !sdp_is_sound(sdp) || n.is_empty() || n.len() > 100 {
            return;
        }
        if !self.peers.contains_key(session) {
            if self.peers.len() >= MAX_OTHERS {
                return;
            }
            // Teklif, sunucunun yeni listesinden önce varabilir.
            let info = Participant {
                user_id: user.to_owned(),
                username: String::new(),
                session_id: session_id.to_owned(),
                muted: false,
                camera: false,
                screen: false,
            };
            self.peers.insert(session.to_owned(), Peer::new(info, false, now));
        }
        let wins = self.session.as_str() < session;
        let peer = self.peers.get_mut(session).unwrap();
        peer.outdated = false;
        if let Some(link) = &peer.link {
            // İki taraf aynı anda teklif ettiyse küçük oturum numarasınınki geçerlidir.
            let ours_waits = link.offered && link.phase != Phase::Settled;
            if link.n == n || (ours_waits && wins) {
                return;
            }
        }
        peer.learn(&body["state"]);
        if let Some(link) = self.replace_link(session, false, Some(n.to_owned())) {
            self.out.push(CallAction::CreateAnswer { link, session: session.to_owned(), sdp: sdp.to_owned() });
        }
    }

    fn remote_answer(&mut self, session: &str, body: &Value) {
        let Some(peer) = self.peers.get_mut(session) else { return };
        let Some(link) = &mut peer.link else { return };
        let Some(sdp) = body["sdp"].as_str() else { return };
        let ours = link.offered && link.phase == Phase::Offered && body["n"].as_str() == Some(link.n.as_str());
        if !ours || !sdp_is_sound(sdp) {
            return;
        }
        link.phase = Phase::Settled;
        let link = link.id;
        peer.outdated = false;
        peer.learn(&body["state"]);
        self.out.push(CallAction::ApplyAnswer { link, sdp: sdp.to_owned() });
    }

    // ───── Durum bildirme ─────

    /// Ekranda gösterilene göre kimden hangi boyda görüntü isteneceği.
    fn aim(&mut self, now: i64) {
        let stage = self.stage();
        let few = self.peers.values().filter(|p| p.shows(Source::Camera)).count() <= 2;
        for (session, peer) in &mut self.peers {
            let on_stage = |source| stage.as_ref().is_some_and(|s| s.session == *session && s.source == source);
            let want = match self.showing {
                Showing::Hidden => Want { camera: CameraWant::None, screen: false },
                Showing::StageOnly => Want {
                    camera: if on_stage(Source::Camera) { CameraWant::Large } else { CameraWant::None },
                    screen: on_stage(Source::Screen),
                },
                Showing::Full => Want {
                    camera: if on_stage(Source::Camera) || (few && stage.is_none() && peer.shows(Source::Camera)) {
                        CameraWant::Large
                    } else {
                        CameraWant::Small
                    },
                    // Paylaşım başlar başlamaz görünsün diye baştan istenir.
                    screen: on_stage(Source::Screen) || !peer.shows(Source::Screen),
                },
            };
            if want != peer.our_want {
                peer.our_want = want;
                peer.want_at = now;
            }
        }
    }

    fn tell(&mut self, now: i64) {
        let media = self.media;
        let ready: Vec<(String, Want)> = self
            .peers
            .iter()
            .filter(|(_, p)| {
                // İlk durum teklif ya da cevapla birlikte gider.
                let Some((told, want)) = &p.sent else { return false };
                let settled = p.link.as_ref().is_some_and(|l| l.phase == Phase::Settled);
                let changed = *told != media || (*want != p.our_want && now - p.want_at >= WANT_DEBOUNCE_MS);
                settled && p.state_ticket.is_none() && p.state_retry_at <= now && changed
            })
            .map(|(s, p)| (s.clone(), p.our_want))
            .collect();
        for (session, want) in ready {
            let ticket = self.send(&session, None, SignalKind::State, (media, want), Value::Null);
            self.peers.get_mut(&session).unwrap().state_ticket = Some(ticket);
        }
    }

    // ───── Görünüm ─────

    fn stage(&self) -> Option<Stage> {
        let at = |session: &String, source| Some(Stage { session: session.clone(), source });
        let first = |source| self.peers.iter().find(|(_, p)| p.shows(source)).map(|(s, _)| s);
        if let Some((session, peer)) = self.pinned.as_ref().and_then(|p| self.peers.get_key_value(p)) {
            if peer.shows(Source::Camera) && !peer.shows(Source::Screen) {
                return at(session, Source::Camera);
            }
        }
        if let Some(session) = first(Source::Screen) {
            return at(session, Source::Screen);
        }
        // Küçük pencereye tek görüntü sığar.
        match self.showing {
            Showing::StageOnly => first(Source::Camera).and_then(|s| at(s, Source::Camera)),
            _ => None,
        }
    }

    fn view(&self) -> CallView {
        CallView {
            muted: self.media.muted,
            camera: self.media.camera,
            screen: self.media.screen,
            camera_pending: self.ask_camera,
            screen_pending: self.ask_screen,
            peers: self
                .peers
                .iter()
                .map(|(session, p)| PeerView {
                    user_id: p.info.user_id.clone(),
                    username: p.info.username.clone(),
                    session: session.clone(),
                    link: p.link.as_ref().map(|l| l.id),
                    status: p.status(),
                    muted: p.known.map_or(p.info.muted, |k| k.muted),
                    camera: p.shows(Source::Camera),
                    screen: p.shows(Source::Screen),
                })
                .collect(),
            stage: self.stage(),
        }
    }

    fn plan(&self) -> Vec<SendPlan> {
        let linked = || self.peers.values().filter(|p| p.link.is_some());
        let cameras = linked().filter(|p| p.wants.camera != CameraWant::None).count();
        let screens = linked().filter(|p| p.wants.screen).count().max(1) as i32;
        let camera = |want| match want {
            CameraWant::None => None,
            // Telefonun yükleme hızı ve kodlayıcısı ikiden fazla büyük görüntüyü kaldırmaz.
            CameraWant::Large if self.phone && cameras <= 2 => {
                Some(Encoding { scale_down: 1.0, fps: 20, min_kbps: 60, max_kbps: 500 })
            }
            CameraWant::Large if !self.phone => {
                Some(Encoding { scale_down: 1.0, fps: 30, min_kbps: 100, max_kbps: 1500 })
            }
            _ => Some(Encoding {
                scale_down: if self.phone { 2.0 } else { 4.0 },
                fps: 15,
                min_kbps: 30,
                max_kbps: 150,
            }),
        };
        let screen = if self.phone {
            Encoding { scale_down: 1.0, fps: 10, min_kbps: 100, max_kbps: 1200 / screens }
        } else {
            Encoding { scale_down: 1.0, fps: 15, min_kbps: 300, max_kbps: (4000 / screens).clamp(300, 2500) }
        };
        linked()
            .filter_map(|p| {
                Some(SendPlan {
                    link: p.link.as_ref()?.id,
                    camera: if self.media.camera { camera(p.wants.camera) } else { None },
                    screen: (self.media.screen && p.wants.screen).then(|| screen.clone()),
                })
            })
            .collect()
    }
}

impl Peer {
    fn new(info: Participant, listed: bool, now: i64) -> Self {
        Peer {
            info,
            listed,
            since: now,
            link: None,
            was_up: false,
            retry_at: None,
            needs_approval: false,
            outdated: false,
            known: None,
            seen: 0,
            wants: DEFAULT_WANT,
            our_want: DEFAULT_WANT,
            want_at: now,
            sent: None,
            state_retry_at: 0,
            state_ticket: None,
        }
    }

    fn learn(&mut self, state: &Value) {
        let Some(seq) = state["seq"].as_u64().filter(|seq| *seq > self.seen) else { return };
        let on = |name: &str| state[name].as_bool().unwrap_or(false);
        self.seen = seq;
        self.known = Some(Media { muted: on("muted"), camera: on("camera"), screen: on("screen") });
        self.wants = Want {
            camera: serde_json::from_value(state["want"]["camera"].clone()).unwrap_or(DEFAULT_WANT.camera),
            screen: state["want"]["screen"].as_bool().unwrap_or(DEFAULT_WANT.screen),
        };
    }

    /// Hem kişinin şifreli bildirimi hem sunucunun listesi açık diyorsa gösterilir.
    fn shows(&self, source: Source) -> bool {
        let Some(known) = self.known.filter(|_| self.link.is_some() && self.was_up) else { return false };
        match source {
            Source::Camera => known.camera && self.info.camera,
            Source::Screen => known.screen && self.info.screen,
        }
    }

    fn status(&self) -> PeerStatus {
        if self.link.as_ref().is_some_and(|l| l.up) {
            PeerStatus::Connected
        } else if self.needs_approval {
            PeerStatus::NeedsApproval
        } else if self.outdated {
            PeerStatus::Outdated
        } else if self.was_up {
            PeerStatus::Reconnecting
        } else {
            PeerStatus::Connecting
        }
    }
}

/// Ses ve görüntü yalnızca parmak izi doğrulanan DTLS üzerinden akabilir ve hat sırası sabittir:
/// mikrofon, kamera, ekran, ekranın sesi. Başka her biçim reddedilir.
fn sdp_is_sound(sdp: &str) -> bool {
    if sdp.len() > MAX_SDP {
        return false;
    }
    let mut session_print = false;
    let mut lines: Vec<(&str, bool)> = Vec::new();
    for line in sdp.lines().map(str::trim_end) {
        if let Some(rest) = line.strip_prefix("m=") {
            let mut parts = rest.split(' ');
            let kind = parts.next().unwrap_or_default();
            if parts.nth(1) != Some("UDP/TLS/RTP/SAVPF") {
                return false;
            }
            lines.push((kind, false));
        } else if line.starts_with("a=crypto:") {
            return false;
        } else if let Some(print) = line.strip_prefix("a=fingerprint:") {
            if !is_sha256(print) {
                return false;
            }
            match lines.last_mut() {
                Some(media) => media.1 = true,
                None => session_print = true,
            }
        }
    }
    lines.iter().map(|(kind, _)| *kind).eq(["audio", "video", "video", "audio"])
        && lines.iter().all(|(_, print)| *print || session_print)
}

fn is_sha256(print: &str) -> bool {
    let Some((method, hex)) = print.split_once(' ') else { return false };
    let bytes: Vec<&str> = hex.trim().split(':').collect();
    method.eq_ignore_ascii_case("sha-256")
        && bytes.len() == 32
        && bytes.iter().all(|b| b.len() == 2 && b.bytes().all(|c| c.is_ascii_hexdigit()))
}
