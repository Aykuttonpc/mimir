//! Şifreli grupların akışı (ADR-028): anahtar paketleri, commit sırası, davetler, üyelik ve
//! gönderme. Bütün istemciler bu kodu kullanır; ağ, saklama ve rehber ev sahibinden gelir.
//! Durumu değiştiren her adım önce saklanır, sonra ağa çıkar.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use openmls_rust_crypto::RustCrypto;
use openmls_traits::random::OpenMlsRand;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};

use crate::group::Draft;
use crate::protocol::normalize;
use crate::{
    group_header, ClaimedPackage, CryptoMachine, GroupChange, GroupDevice, GroupError, GroupMachine, Item, LeafStatus,
    OpenedItem, OutgoingCommit, StatePart,
};

const POOL: u32 = 30;
const POOL_LOW: u32 = 10;
/// Grubun üye ve cihaz listesi yazarken en fazla bu kadar eski olabilir.
const CHECK_TTL: Duration = Duration::from_secs(60);
const ATTEMPTS: usize = 4;
const SWITCHED: &str = "Bundan sonraki mesajlar uçtan uca şifreli. Önceki mesajlar şifresiz gönderildi.";
const FROM_START: &str = "Mesajlar uçtan uca şifreli.";
const SETTING_UP: &str = "Grubun şifrelemesi kuruluyor. Kuranın uygulaması bağlanınca tamamlanır; o zamana kadar mesaj gönderilemez.";
const NOT_JOINED: &str = "Bu cihaz grubun anahtarını bekliyor. Grup yöneticisi ya da öteki cihazın açılınca kendiliğinden gelir.";
const SOMEONE: &str = "Adı bilinmeyen biri";

type Position = (u32, u64);
type Result<T> = std::result::Result<T, FlowError>;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum FlowError {
    #[error("sunucu isteği reddetti: {status} {code}")]
    Refused { status: u16, code: String },
    #[error("sunucuya ulaşılamadı")]
    Network,
    #[error("onay bekleyen cihaz var")]
    NeedsApproval,
    #[error("şifreli mesaj alabilen cihaz yok")]
    NoDevices,
    #[error("henüz hazır olmayanlar: {names}")]
    NotReady { names: String },
    #[error("bu cihaz grubun anahtarını bekliyor")]
    NotJoined,
    #[error("{kind}")]
    Group { kind: GroupError },
    /// Ev sahibinin kendi hatası; akış yorumlamaz, olduğu gibi geri taşır.
    #[error("{reason}")]
    Host { reason: String },
}

impl From<GroupError> for FlowError {
    fn from(kind: GroupError) -> Self {
        Self::Group { kind }
    }
}

impl From<uniffi::UnexpectedUniFFICallbackError> for FlowError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Host { reason: e.reason }
    }
}

/// Sohbete yazılacak sistem satırı. Kimlik dönemden türer: yeniden işlenen commit ikinci satır açmaz.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupNotice {
    pub id: String,
    pub conversation_id: String,
    pub by_user_id: String,
    pub body: String,
    /// Sunucunun zamanı; boşsa şimdi.
    pub created_at: Option<String>,
}

/// Akışın istemciden istedikleri. Çağrılar eşzamanlıdır; akış hiçbirini kendi kilidiyle çağırmaz.
#[uniffi::export(with_foreign)]
pub trait GroupHost: Send + Sync {
    /// Yanıt gövdesini JSON olarak döndürür; gövde yoksa boş dizge.
    fn request(&self, method: String, path: String, body: Option<String>) -> Result<String>;
    /// Hepsi ya da hiçbiri yazılmalı.
    fn save(&self, parts: Vec<StatePart>) -> Result<()>;
    fn refresh_directory(&self, user_id: String, force: bool) -> Result<()>;
    /// Sunucudaki mesaj kuyruğunu boşaltır; şifreli grup mesajlarını akışın `open`'ıyla açar.
    fn drain(&self) -> Result<()>;
    fn refresh_conversations(&self) -> Result<()>;
    fn names(&self) -> Result<HashMap<String, String>>;
    fn remember_names(&self, names: HashMap<String, String>) -> Result<()>;
    fn note(&self, notice: GroupNotice) -> Result<()>;
}

/// Şifrelenmiş içeriği sunucuya yazar; dönem değişmişse yeni içerikle yeniden çağrılır.
#[uniffi::export(with_foreign)]
pub trait GroupPost: Send + Sync {
    fn post(&self, content: String) -> Result<String>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct GroupBlocker {
    pub username: String,
    /// Boşsa kişinin hiç cihazı yoktur.
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct GroupMember {
    pub user_id: String,
    pub username: String,
    /// Grubun mesajlarını okuyabilen cihaz sayısı.
    pub devices: u32,
    pub needs_approval: bool,
    /// Üye listesinde yok ama anahtarı hâlâ var; sıradaki mesajdan önce anahtar yenilenir.
    pub left: bool,
    /// Gruba alındı ama eklenebilecek cihazı yok; uygulamasını güncelleyince kendiliğinden katılır.
    pub waiting: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct GroupSecurityView {
    pub encrypted: bool,
    /// Bu cihaz grubun anahtarına sahip.
    pub joined: bool,
    pub can_encrypt: bool,
    pub can_reset: bool,
    pub blockers: Vec<GroupBlocker>,
    pub members: Vec<GroupMember>,
    pub text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    conversation_id: String,
    generation: u32,
    epoch: u64,
    joined: bool,
    /// Eski sunucu bildirmez.
    #[serde(default)]
    waiting: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Device {
    user_id: String,
    curve25519: String,
}

#[derive(Deserialize)]
struct Blocker {
    username: String,
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerState {
    encrypted: bool,
    generation: u32,
    epoch: u64,
    joined: bool,
    members: Vec<String>,
    rejoining: Vec<Device>,
    missing: Vec<Device>,
    gone: Vec<Device>,
    ready: bool,
    blockers: Vec<Blocker>,
    can_reset: bool,
    #[serde(default)]
    from_start: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Commit {
    epoch: u64,
    content: String,
    created_at: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Welcome {
    id: String,
    conversation_id: String,
    generation: u32,
    epoch: u64,
    content: String,
    created_at: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Package {
    user_id: String,
    curve25519: String,
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackageCount {
    count: u32,
    has_last_resort: bool,
}

#[derive(Deserialize)]
struct Detail {
    members: Vec<Person>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Person {
    user_id: String,
    username: String,
    #[serde(default)]
    role: String,
}

/// Birebir zarftan ayrılır; grup zarfı birebir çözücüye hiç verilmemelidir.
#[uniffi::export]
pub fn is_group_envelope(content: &str) -> bool {
    content.starts_with("mimir-e2ee:g1:")
}

/// Sunucunun kesin reddi: aynı istek yinelenirse sonuç değişmez.
fn settled(error: &FlowError) -> bool {
    matches!(error, FlowError::Refused { status, .. }
        if (400..500).contains(status) && ![401, 408, 429].contains(status))
}

/// Tek bir grubun reddedilen isteği bütün eşitlemeyi durdurmasın.
fn tolerate<T>(outcome: Result<T>) -> Result<Option<T>> {
    match outcome {
        Ok(value) => Ok(Some(value)),
        Err(
            FlowError::Refused { .. } | FlowError::Group { .. } | FlowError::NeedsApproval | FlowError::NotJoined,
        ) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Yalnızca bellekte: yeniden açılışta hepsi sunucudan öğrenilir.
#[derive(Default)]
struct Memory {
    acked: HashMap<String, Position>,
    checked: HashMap<String, Instant>,
    /// Daveti, onaylanmamış bir cihaz yüzünden bekleyen gruplar.
    waiting: BTreeSet<String>,
    /// Cihazı onay bekleyen kişiler.
    blocked: BTreeSet<String>,
    draining: bool,
    /// Bekleyenleri eklerken eşitleme kendini yeniden çağırmasın.
    admitting: bool,
    /// Eklenmesi bir kez denenmiş cihazlar; onay bekleyen cihaz her eşitlemede yeniden denenmesin.
    tried: BTreeSet<(String, String)>,
}

/// Bir oturumun grup durumu.
pub struct GroupCore {
    machine: Arc<CryptoMachine>,
    groups: Arc<GroupMachine>,
    key: Vec<u8>,
    memory: Mutex<Memory>,
}

impl GroupCore {
    pub fn new(machine: Arc<CryptoMachine>, groups: Arc<GroupMachine>, key: Vec<u8>) -> Self {
        Self { machine, groups, key, memory: Mutex::default() }
    }

    /// Yeni onaylanan kendi cihazımız ya da yeni güvenilen biri sıradaki mesajı beklemesin.
    pub fn recheck(&self) {
        let mut memory = self.memory();
        memory.checked.clear();
        memory.tried.clear();
    }

    pub fn with<'a>(&'a self, host: &'a dyn GroupHost) -> GroupFlow<'a> {
        GroupFlow { core: self, host }
    }

    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Akışın tek bir çağrılık görünümü.
#[derive(Clone, Copy)]
pub struct GroupFlow<'a> {
    core: &'a GroupCore,
    host: &'a dyn GroupHost,
}

impl GroupFlow<'_> {
    fn groups(&self) -> &GroupMachine {
        &self.core.groups
    }

    fn send(&self, method: &str, path: &str, body: Option<Value>) -> Result<()> {
        self.host.request(method.into(), path.into(), body.map(|b| b.to_string())).map(|_| ())
    }

    fn call<T: DeserializeOwned>(&self, method: &str, path: &str, body: Option<Value>) -> Result<T> {
        let reply = self.host.request(method.into(), path.into(), body.map(|b| b.to_string()))?;
        serde_json::from_str(&reply).map_err(|_| FlowError::Refused { status: 200, code: "unexpected_reply".into() })
    }

    pub fn save(&self) -> Result<()> {
        let changes = self.groups().changes(self.core.key.clone())?;
        if !changes.parts.is_empty() {
            self.host.save(changes.parts)?;
            self.groups().changes_saved(changes.revision);
        }
        Ok(())
    }

    /// Bu cihazın gruplara eklenebilmesi için paket havuzunu tamamlar.
    pub fn publish_key_packages(&self) -> Result<()> {
        let groups = self.groups();
        let stock: PackageCount = match self.call("GET", "api/mls/key-packages/count", None) {
            Ok(stock) => stock,
            // Eski sunucu grupları henüz şifrelemiyor.
            Err(FlowError::Refused { .. }) => return Ok(()),
            Err(e) => return Err(e),
        };
        groups.rotate_key_packages(stock.has_last_resort)?;
        let ready = groups.unpublished_key_packages().iter().filter(|p| !p.last_resort).count() as u32;
        let have = stock.count.saturating_add(ready);
        if have < POOL_LOW {
            groups.generate_key_packages(POOL - have)?;
        }
        // Özel yarısı saklanmadan yüklenen paketle gelen davet açılamazdı.
        self.save()?;
        let fresh = groups.unpublished_key_packages();
        if fresh.is_empty() {
            return Ok(());
        }
        let packages: Vec<_> = fresh
            .iter()
            .map(|p| json!({ "id": p.id, "content": p.content, "lastResort": p.last_resort }))
            .collect();
        if tolerate(self.send("POST", "api/mls/key-packages", Some(json!({ "packages": packages }))))?.is_some() {
            groups.mark_key_packages_published(fresh.into_iter().map(|p| p.id).collect());
            self.save()?;
        }
        Ok(())
    }

    // ───────────── Eşitleme ─────────────

    /// Sıra önemli: grup durumu mesajlardan önce okunur ama sonra uygulanır. Böylece kuyruktaki
    /// eski dönem mesajları anahtarı silinmeden, çevrilmeden önceki düz mesajlar da okunur.
    /// Cihazı onay bekleyen kişileri döndürür.
    pub fn sync(&self) -> Result<Vec<String>> {
        {
            let mut memory = self.core.memory();
            memory.waiting.clear();
            memory.blocked.clear();
        }
        let before = self.groups().conversations();
        let listed: Vec<Listed> = match self.call("GET", "api/mls/groups", None) {
            Ok(list) => list,
            Err(FlowError::Refused { status: 400 | 404, .. }) => {
                self.drain()?;
                return Ok(Vec::new());
            }
            Err(e) => return Err(e),
        };
        self.drain()?;
        for group in &listed {
            self.groups().pin_encrypted(group.conversation_id.clone());
            tolerate(self.follow(group))?;
        }
        for id in before.iter().filter(|id| !listed.iter().any(|g| g.conversation_id == **id)) {
            self.groups().forget(id.clone());
        }
        for (id, draft) in self.groups().drafts() {
            match listed.iter().find(|g| g.conversation_id == id) {
                // Gönderilmiş kuruluş aşağıda çözülür.
                Some(group) if group.generation == 0 => {
                    if !self.creating(&id) {
                        tolerate(self.establish(&id, &draft))?;
                    }
                }
                // Kurulmuş ya da sunucuya hiç ulaşmamış.
                _ => self.groups().set_draft(&id, None),
            }
        }
        self.save()?;
        for id in self.groups().pending_conversations() {
            tolerate(self.resolve(&id))?;
        }
        self.admit_waiting(&listed)?;
        Ok(self.core.memory().blocked.iter().cloned().collect())
    }

    /// Bekleyen cihazı kimsenin yazmasını beklemeden yöneticinin ya da sahibinin istemcisi ekler.
    /// Öbür üyeler aynı işi yazarken yapar; hepsi birden davransa paketler boşa harcanırdı.
    fn admit_waiting(&self, listed: &[Listed]) -> Result<()> {
        if std::mem::replace(&mut self.core.memory().admitting, true) {
            return Ok(());
        }
        let outcome = self.groups().conversations().iter().try_for_each(|id| {
            let waiting = listed.iter().any(|g| g.conversation_id == *id && g.joined && g.waiting);
            tolerate(self.admit(id, waiting)).map(|_| ())
        });
        self.core.memory().admitting = false;
        outcome
    }

    fn admit(&self, id: &str, waiting: bool) -> Result<()> {
        let invited = self.groups().invited(id);
        let unannounced = self.groups().unannounced(id);
        if invited.is_empty() && !unannounced && !waiting {
            return Ok(());
        }
        let state = self.state(id)?;
        let me = self.me();
        // Canlı grupta `can_reset` yalnızca yöneticidedir.
        let mine = |d: &Device| state.can_reset || d.user_id == me;
        let mut ready: Vec<_> =
            state.missing.iter().chain(&state.rejoining).filter(|d| mine(d)).map(|d| d.curve25519.clone()).collect();
        ready.retain(|curve| !self.core.memory().tried.contains(&(id.to_owned(), curve.clone())));
        if state.joined && (!ready.is_empty() || unannounced && state.can_reset) {
            tolerate(self.maintain(id, true))?;
            self.core.memory().tried.extend(ready.into_iter().map(|curve| (id.to_owned(), curve)));
        }
        Ok(())
    }

    fn follow(&self, group: &Listed) -> Result<()> {
        let id = &group.conversation_id;
        if self.creating(id) {
            tolerate(self.resolve(id))?;
        }
        // Yeniden eklenen cihaz eski anahtarın commit'lerini izleseydi kendi çıkarılışını uygulardı.
        if self.position(id).is_none_or(|(generation, _)| generation < group.generation)
            || !group.joined
            || self.groups().is_rejoining(id.clone())
        {
            self.take_welcomes()?;
        }
        if self.is_waiting(id) {
            return Ok(());
        }
        let current = self.position(id).filter(|(generation, _)| *generation == group.generation);
        match current {
            Some(_) if group.joined => self.catch_up(id, group.epoch)?,
            // Bir üye onu yeniden ekleyene kadar bu anahtarla yazılamaz.
            Some((_, epoch)) if epoch <= group.epoch => self.groups().mark_rejoining(id.clone()),
            None if group.joined => self.ask_rejoin(id)?,
            _ => {}
        }
        self.save()?;
        self.acknowledge(id)
    }

    fn position(&self, id: &str) -> Option<Position> {
        self.groups().epoch(id.to_owned()).map(|e| (e.generation, e.epoch))
    }

    fn is_waiting(&self, id: &str) -> bool {
        self.core.memory().waiting.contains(id)
    }

    fn creating(&self, id: &str) -> bool {
        self.groups().pending_commit(id.to_owned()).is_some_and(|out| out.epoch == 0)
    }

    fn acknowledge(&self, id: &str) -> Result<()> {
        let Some((generation, epoch)) = self.position(id) else { return Ok(()) };
        if self.core.memory().acked.get(id) == Some(&(generation, epoch)) {
            return Ok(());
        }
        let body = json!({ "generation": generation, "epoch": epoch });
        if tolerate(self.send("POST", &format!("api/mls/{id}/ack"), Some(body)))?.is_some() {
            self.core.memory().acked.insert(id.to_owned(), (generation, epoch));
        }
        Ok(())
    }

    fn ask_rejoin(&self, id: &str) -> Result<()> {
        self.groups().mark_rejoining(id.to_owned());
        self.save()?;
        tolerate(self.send("POST", &format!("api/mls/{id}/rejoin"), None)).map(|_| ())
    }

    /// Sıradaki commit'leri `target` dönemine kadar uygular.
    fn catch_up(&self, id: &str, target: u64) -> Result<()> {
        while let Some((generation, local)) = self.position(id).filter(|(_, epoch)| *epoch < target) {
            let path = format!("api/mls/{id}/commits?generation={generation}&after={local}");
            let page: Vec<Commit> = self.call("GET", &path, None)?;
            let mut moved = false;
            for commit in page.into_iter().take_while(|c| c.epoch < target) {
                match self.groups().apply_commit(id.to_owned(), generation, commit.epoch, commit.content) {
                    Ok(Some(change)) => {
                        self.note(&change, Some(commit.created_at))?;
                        moved = true;
                    }
                    Ok(None) => {}
                    Err(_) => {
                        moved = false;
                        break;
                    }
                }
            }
            self.save()?;
            if !moved {
                // Eksik ya da bozuk commit: bu dönemden sonrası hiçbir zaman açılamaz.
                self.ask_rejoin(id)?;
                return Err(GroupError::MissedCommits.into());
            }
        }
        Ok(())
    }

    fn take_welcomes(&self) -> Result<()> {
        let welcomes: Vec<Welcome> = self.call("GET", "api/mls/welcomes", None)?;
        for welcome in welcomes {
            match self.accept_welcome(&welcome) {
                Ok(change) => {
                    self.note(&change, Some(welcome.created_at))?;
                    self.save()?;
                    tolerate(self.send("DELETE", &format!("api/mls/welcomes/{}", welcome.id), None))?;
                    self.acknowledge(&welcome.conversation_id)?;
                }
                Err(FlowError::NeedsApproval) => {
                    self.core.memory().waiting.insert(welcome.conversation_id);
                }
                Err(FlowError::Group { .. }) => {
                    tolerate(self.send("DELETE", &format!("api/mls/welcomes/{}", welcome.id), None))?;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn accept_welcome(&self, welcome: &Welcome) -> Result<GroupChange> {
        let id = &welcome.conversation_id;
        let join = || self.groups().join(id.clone(), welcome.generation, welcome.content.clone());
        let mut outcome = join();
        // Sunucu bizi yeniden ekletmiş ama yerelde istek kaydı yok: eskisi bırakılır.
        if outcome == Err(GroupError::AlreadyMember)
            && self.position(id).is_some_and(|local| local < (welcome.generation, welcome.epoch))
        {
            self.groups().mark_rejoining(id.clone());
            outcome = join();
        }
        if !matches!(outcome, Err(GroupError::UnknownDevice | GroupError::UntrustedDevice)) {
            return Ok(outcome?);
        }
        // Ekleyen kişi bu arada ayrılmış olabilir; anahtarı yenilenene kadar ağaçta durur.
        let state = self.state(id)?;
        let mut members: BTreeSet<_> =
            state.members.into_iter().chain(state.gone.into_iter().map(|d| d.user_id)).collect();
        // Ağaçtan da çıkmış olabilir; o zaman yalnızca davet söyler. Doğrulanmamış ad adrese girer, biçimi denetlenir.
        members.extend(self.groups().take_unknown_inviter().filter(|u| u.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')));
        for user in &members {
            self.refresh_quietly(user, true)?;
        }
        match join() {
            Err(GroupError::UntrustedDevice) => {
                let waiting: Vec<_> = members.into_iter().filter(|user| self.awaits_approval(user)).collect();
                self.core.memory().blocked.extend(waiting);
                Err(FlowError::NeedsApproval)
            }
            other => Ok(other?),
        }
    }

    /// Gruptan ayrılmış birinin rehberi okunamayabilir; bu, kuyruğu durdurmamalı.
    fn refresh_quietly(&self, user: &str, force: bool) -> Result<()> {
        tolerate(self.host.refresh_directory(user.into(), force)).map(|_| ())
    }

    fn awaits_approval(&self, user: &str) -> bool {
        self.core.machine.devices_of(user.to_owned()).iter().any(|d| d.active && !d.trusted)
    }

    fn drain(&self) -> Result<()> {
        self.core.memory().draining = true;
        let outcome = self.host.drain();
        self.core.memory().draining = false;
        outcome
    }

    pub fn open(&self, sender: &str, conversation: &str, message: &str, content: &str) -> Result<OpenedItem> {
        let id = conversation;
        let header = group_header(content).ok_or(GroupError::InvalidMessage)?;
        let missing = || self.position(id).is_none_or(|(generation, _)| generation < header.generation);
        if missing() && !self.core.machine.is_direct(id.to_owned()) {
            if self.creating(id) {
                tolerate(self.resolve(id))?;
            }
            if missing() && !self.is_waiting(id) {
                self.take_welcomes()?;
            }
            if self.is_waiting(id) {
                return Err(FlowError::NeedsApproval);
            }
        }
        if self.position(id).is_some_and(|(g, epoch)| g == header.generation && epoch < header.epoch) {
            if let Err(e) = self.catch_up(id, header.epoch) {
                return Err(if settled(&e) { GroupError::MissedCommits.into() } else { e });
            }
            self.acknowledge(id)?;
        }

        let open = || self.groups().open(sender.into(), id.into(), message.into(), content.into());
        let mut outcome = open();
        if matches!(outcome, Err(GroupError::UnknownDevice | GroupError::UntrustedDevice)) {
            let force = matches!(outcome, Err(GroupError::UnknownDevice));
            self.refresh_quietly(sender, force)?;
            outcome = open();
        }
        if matches!(outcome, Err(GroupError::UntrustedDevice)) {
            self.core.memory().blocked.insert(sender.to_owned());
            return Err(FlowError::NeedsApproval);
        }
        Ok(outcome?)
    }

    // ───────────── Commit ─────────────

    /// Saklanmış commit'i gönderir. Yanıt kaybolduysa aynı kimlikle yinelenir; sunucu
    /// aynı commit'i ikinci kez uygulamaz.
    fn resolve(&self, id: &str) -> Result<()> {
        let Some(out) = self.groups().pending_commit(id.to_owned()) else { return Ok(()) };
        if let Err(e) = self.submit(&out) {
            if settled(&e) {
                self.groups().commit_rejected(id.to_owned())?;
                self.save()?;
            }
            return Err(e);
        }
        if out.epoch == 0 && !self.core.memory().draining {
            // Çevrilmeden önce gelen düz mesajlar, grup sabitlenmeden okunmalı.
            self.drain()?;
        }
        if self.groups().pending_commit(id.to_owned()).is_some_and(|p| p.id == out.id) {
            let change = self.groups().commit_accepted(id.to_owned(), out.id)?;
            self.note(&change, None)?;
            self.save()?;
        }
        self.acknowledge(id)
    }

    fn submit(&self, out: &OutgoingCommit) -> Result<()> {
        let (mut joining, mut leaving) = (Vec::new(), Vec::new());
        if out.epoch > 0 && !(out.users_added.is_empty() && out.users_removed.is_empty()) {
            // Kişi bu arada kendisi ayrılmış olabilir; sunucuda olmayan üye çıkarılamaz.
            let members = tolerate(self.state(&out.conversation_id))?.map(|s| s.members).unwrap_or_default();
            joining = out.users_added.iter().filter(|u| !members.contains(u)).collect();
            leaving = out.users_removed.iter().filter(|u| members.contains(u)).collect();
        }
        let curves = |list: &[GroupDevice]| list.iter().map(|d| d.curve25519.clone()).collect::<Vec<_>>();
        let body = json!({
            "id": out.id, "generation": out.generation, "epoch": out.epoch,
            "content": out.commit, "welcome": out.welcome,
            "added": curves(&out.added), "removed": curves(&out.removed),
            "addedUsers": joining, "removedUsers": leaving,
        });
        self.send("POST", &format!("api/mls/{}/commits", out.conversation_id), Some(body))
    }

    fn claim(&self, devices: &[String]) -> Result<Vec<ClaimedPackage>> {
        if devices.is_empty() {
            return Ok(Vec::new());
        }
        let found: Vec<Package> = self.call("POST", "api/mls/key-packages/claim", Some(json!({ "devices": devices })))?;
        Ok(found
            .into_iter()
            .map(|p| ClaimedPackage { user_id: p.user_id, curve25519: p.curve25519, content: p.content })
            .collect())
    }

    fn change(
        &self,
        id: &str,
        packages: Vec<ClaimedPackage>,
        remove: Vec<GroupDevice>,
        left: Vec<String>,
    ) -> Result<()> {
        self.groups().prepare_change(new_id()?, id.to_owned(), packages, remove, left)?;
        self.save()?;
        self.resolve(id)
    }

    fn state(&self, id: &str) -> Result<ServerState> {
        self.call("GET", &format!("api/mls/{id}"), None)
    }

    // ───────────── Gönderme ─────────────

    pub fn post<T>(&self, item: &Item, post: impl Fn(&str) -> Result<T>) -> Result<T> {
        let id = &item.conversation_id;
        let mut last = FlowError::NotJoined;
        for attempt in 0..ATTEMPTS {
            self.maintain(id, attempt > 0)?;
            let content = match self.groups().seal(item.clone()) {
                Ok(content) => content,
                Err(GroupError::UntrustedDevice) => return Err(FlowError::NeedsApproval),
                Err(GroupError::NoGroup) => return Err(FlowError::NotJoined),
                Err(e @ (GroupError::StaleDevice | GroupError::CommitPending)) => {
                    last = e.into();
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            self.save()?;
            match post(&content) {
                Err(FlowError::Refused { status: 409, code })
                    if ["stale_epoch", "rekey_required", "not_in_group"].contains(&code.as_str()) =>
                {
                    self.sync()?;
                    last = FlowError::Refused { status: 409, code };
                }
                outcome => return outcome,
            }
        }
        Err(last)
    }

    /// Yazmadan önce ağacı üye listesine uydurur: ayrılan ve silinen cihaz çıkar, üyelerin
    /// güvenilen yeni cihazları girer. Sunucunun listesine bakarak yeni kişi hiç eklenmez.
    fn maintain(&self, id: &str, force: bool) -> Result<()> {
        let groups = self.groups();
        let recent = self.core.memory().checked.get(id).is_some_and(|t| t.elapsed() < CHECK_TTL);
        let pending = groups.pending_commit(id.to_owned()).is_some();
        if recent && !force && !pending && self.position(id).is_some() {
            return Ok(());
        }
        if pending {
            tolerate(self.resolve(id))?;
        }
        let mut state = self.state(id)?;
        if !state.joined || self.position(id) != Some((state.generation, state.epoch)) {
            self.sync()?;
            state = self.state(id)?;
        }
        if !state.encrypted || !state.joined || self.position(id).is_none() {
            return Err(if self.is_waiting(id) { FlowError::NeedsApproval } else { FlowError::NotJoined });
        }

        let changed: BTreeSet<_> =
            state.missing.iter().chain(&state.rejoining).chain(&state.gone).map(|d| &d.user_id).collect();
        for user in changed {
            self.refresh_quietly(user, true)?;
        }
        let absent: Vec<_> = groups.invited(id).into_iter().filter(|u| !state.members.contains(u)).collect();
        let rejoining: Vec<_> = state.rejoining.iter().map(|d| d.curve25519.clone()).collect();
        let plan = || groups.plan(id.to_owned(), state.members.clone(), rejoining.clone());
        let mut todo = plan()?;
        // Beklenmeyen çıkarma ve onay bekleyen cihaz, rehberimizin eskimesinden de olabilir.
        let surprising = todo
            .remove
            .iter()
            .filter(|d| state.members.contains(&d.user_id) && !rejoining.contains(&d.curve25519))
            .map(|d| (d.user_id.clone(), true));
        let doubtful: BTreeSet<_> =
            surprising.chain(todo.waiting.iter().map(|d| (d.user_id.clone(), false))).collect();
        if !doubtful.is_empty() {
            for (user, force) in &doubtful {
                self.refresh_quietly(user, *force)?;
            }
            todo = plan()?;
        }

        let claimable: Vec<_> = todo
            .add
            .iter()
            .map(|d| d.curve25519.clone())
            .filter(|c| rejoining.contains(c) || state.missing.iter().any(|d| d.curve25519 == *c))
            .collect();
        let packages = self.claim(&claimable)?;
        if !packages.is_empty() || !todo.remove.is_empty() || todo.refresh {
            let left: Vec<_> = todo
                .remove
                .iter()
                .filter(|d| !state.members.contains(&d.user_id))
                .map(|d| d.user_id.clone())
                .chain(absent)
                .collect();
            let outcome = match self.change(id, packages, todo.remove.clone(), left.clone()) {
                Err(FlowError::Group {
                    kind: GroupError::InvalidPackage | GroupError::UntrustedDevice | GroupError::UnknownDevice,
                }) => {
                    // Bozuk paket yalnızca kendi sahibini dışarıda bırakır, grubu durdurmaz.
                    if todo.remove.is_empty() && !todo.refresh {
                        Ok(())
                    } else {
                        self.change(id, Vec::new(), todo.remove, left)
                    }
                }
                other => other,
            };
            if tolerate(outcome)?.is_none() {
                // Dönemi başkası kazandı; sıradaki deneme onun üstüne kurar.
                return self.sync().map(|_| ());
            }
        }
        self.core.memory().checked.insert(id.to_owned(), Instant::now());
        Ok(())
    }

    pub fn add_own_devices(&self) {
        self.core.recheck();
        for id in self.groups().conversations() {
            let _ = self.maintain(&id, true);
        }
    }

    // ───────────── Kullanıcının kararları ─────────────

    pub fn security(&self, conversation: &str) -> Result<GroupSecurityView> {
        let people = self.people(conversation)?;
        let me = &self.me();
        let own = self.core.machine.identity_keys().curve25519;
        let admin = people.iter().any(|p| p.user_id == *me && p.role != "Member");
        let pinned = self.groups().is_encrypted(conversation.to_owned());
        let state = match self.state(conversation) {
            Ok(state) => Some(state),
            Err(FlowError::Refused { status: 404, .. }) => None,
            Err(e) => return Err(e),
        };
        let encrypted = pinned || state.as_ref().is_some_and(|s| s.encrypted);
        let leaves = self.groups().members(conversation.to_owned()).unwrap_or_default();
        let joined = encrypted && !leaves.is_empty() && state.as_ref().is_some_and(|s| s.joined);
        let invited = self.groups().invited(conversation);
        let member = |user: &str, username: String, left: bool| GroupMember {
            devices: leaves.iter().filter(|l| l.user_id == user).count() as u32,
            needs_approval: !left
                && (self.awaits_approval(user)
                    || leaves.iter().any(|l| {
                        l.user_id == user && l.status == LeafStatus::Waiting && l.curve25519 != own
                    })),
            user_id: user.to_owned(),
            username,
            left,
            waiting: !left && invited.contains(user) && !leaves.iter().any(|l| l.user_id == user),
        };
        let mut members: Vec<_> = people.iter().map(|p| member(&p.user_id, p.username.clone(), false)).collect();
        // Mesajı kimin okuyabildiğini sunucunun listesi değil, doğrulanmış ağaç söyler.
        let extra: BTreeSet<_> =
            leaves.iter().map(|l| &l.user_id).filter(|u| !people.iter().any(|p| p.user_id == **u)).collect();
        if !extra.is_empty() {
            let names = self.host.names()?;
            members.extend(extra.into_iter().map(|u| {
                member(u, names.get(u).cloned().unwrap_or_else(|| SOMEONE.into()), true)
            }));
        }
        let ready = state.as_ref().is_some_and(|s| s.ready);
        let blockers: Vec<_> = state
            .iter()
            .flat_map(|s| &s.blockers)
            .map(|b| GroupBlocker { username: b.username.clone(), label: b.label.clone() })
            .collect();
        let late = joined_names(members.iter().filter(|m| m.waiting && !m.needs_approval).map(|m| m.username.clone()));
        let text = if joined {
            let mode = if state.as_ref().is_some_and(|s| s.from_start) { FROM_START } else { SWITCHED };
            if late.is_empty() { mode.to_owned() } else { format!("{mode} Güncelleyince katılacak: {late}.") }
        } else if state.as_ref().is_some_and(|s| s.encrypted && s.generation == 0) {
            SETTING_UP.to_owned()
        } else if encrypted {
            NOT_JOINED.to_owned()
        } else if state.is_none() {
            "Uçtan uca şifreli değil. Sunucu grup şifrelemesini henüz desteklemiyor.".to_owned()
        } else if ready {
            "Uçtan uca şifreli değil. Bütün üyeler hazır; grubun yöneticisi şifrelemeyi açabilir.".to_owned()
        } else {
            let names = joined_names(blockers.iter().map(|b| b.username.clone()));
            format!("Uçtan uca şifreli değil. Uygulamasını güncellemesi beklenenler: {names}.")
        };
        Ok(GroupSecurityView {
            encrypted,
            joined,
            can_encrypt: !encrypted && ready && admin,
            can_reset: encrypted && state.is_some_and(|s| s.can_reset),
            blockers,
            members,
            text,
        })
    }

    /// Yeni grubu baştan şifreli açar. Sunucuda grup, anahtarı kurulmadan önce de düz mesaj
    /// almaz; kurulum yarıda kalırsa sıradaki eşitleme ya da ilk mesaj tamamlar.
    pub fn create(&self, name: &str, users: &[String], pomodoro: bool) -> Result<String> {
        let users = users.iter().map(|u| normalize(u)).filter(|u| *u != self.me()).collect();
        let draft = Draft { name: name.trim().to_owned(), users, pomodoro };
        // Yanıtı kaybolan istek aynı kimlikle yinelenir; ikinci bir grup açılmaz.
        let same = self.groups().drafts().into_iter().find(|(_, d)| *d == draft);
        let id = same.map_or_else(new_id, |(id, _)| Ok(id))?;
        self.groups().set_draft(&id, Some(draft.clone()));
        self.save()?;
        let body = json!({ "id": id, "name": draft.name, "memberIds": draft.users, "pomodoro": pomodoro });
        if let Err(e) = self.send("POST", "api/conversations/encrypted", Some(body)) {
            if settled(&e) {
                self.groups().set_draft(&id, None);
                self.save()?;
            }
            return Err(match e {
                // Eski sunucu bu ucu tanımaz; düz gruba düşülmez.
                FlowError::Refused { status: 404 | 405, .. } => {
                    FlowError::Refused { status: 404, code: "encrypted_groups_unsupported".into() }
                }
                e => e,
            });
        }
        // Grup açıldı; buradan sonraki aksaklık onu geri almaz.
        if self.establish(&id, &draft).is_ok() {
            let _ = self.maintain(&id, true);
        }
        let _ = self.host.refresh_conversations();
        Ok(id)
    }

    /// Grubun ilk anahtarını kurar. Cihazı hazır olmayan kişi kurulumu durdurmaz, bekleyenler
    /// listesine yazılır.
    fn establish(&self, id: &str, draft: &Draft) -> Result<()> {
        self.groups().pin_encrypted(id.to_owned());
        let state = self.state(id)?;
        if state.generation == 0 {
            let members: Vec<_> = state.members.into_iter().filter(|u| draft.users.contains(u) || *u == self.me()).collect();
            self.found_with(id, 1, members)?;
        }
        self.groups().set_draft(id, None);
        self.save()
    }

    /// Hazır cihazlarla kurar; hiç cihazı eklenemeyenler gruba sonradan alınır.
    fn found_with(&self, id: &str, generation: u32, members: Vec<String>) -> Result<()> {
        let mut devices = Vec::new();
        for user in &members {
            self.refresh_quietly(user, true)?;
            devices.extend(self.trusted(user));
        }
        let packages = self.groups().usable(self.claim(&devices)?);
        let me = self.me();
        let absent = |u: &String| *u != me && !packages.iter().any(|p| p.user_id == *u);
        let invited = members.into_iter().filter(absent).collect();
        self.found(id, generation, packages, invited)
    }

    /// Grubu geri dönüşsüz olarak şifreliye çevirir. Bütün üyelerin bütün cihazları güvenilir olmalı.
    pub fn encrypt(&self, conversation: &str) -> Result<()> {
        self.sync()?;
        let state = self.state(conversation)?;
        if state.encrypted {
            return Ok(());
        }
        if !state.ready {
            return Err(FlowError::NotReady { names: joined_names(state.blockers.into_iter().map(|b| b.username)) });
        }
        let mut devices = Vec::new();
        for user in &state.members {
            self.host.refresh_directory(user.clone(), true)?;
            if self.awaits_approval(user) {
                return Err(FlowError::NeedsApproval);
            }
            devices.extend(self.trusted(user));
        }
        let packages = self.claim(&devices)?;
        if packages.len() != devices.len() {
            return Err(FlowError::Refused { status: 409, code: "device_list_changed".into() });
        }
        self.found(conversation, 1, packages, BTreeSet::new())
    }

    /// Anahtarı kimsede kalmayan ya da bozulan grubu yeni anahtarla baştan kurar.
    pub fn reset(&self, conversation: &str) -> Result<()> {
        let unfinished = self.groups().drafts().contains_key(conversation);
        self.sync()?;
        let state = self.state(conversation)?;
        if unfinished && state.joined {
            return Ok(());
        }
        if !state.encrypted || !state.can_reset {
            return Err(FlowError::Refused { status: 403, code: String::new() });
        }
        self.found_with(conversation, state.generation + 1, state.members)?;
        // Duyuru gecikse de kurulum tamamdır; sıradaki eşitleme yineler.
        let _ = self.maintain(conversation, true);
        Ok(())
    }

    fn found(
        &self,
        id: &str,
        generation: u32,
        packages: Vec<ClaimedPackage>,
        invited: BTreeSet<String>,
    ) -> Result<()> {
        self.groups().prepare_group(new_id()?, id, generation, packages, Some(invited))?;
        self.save()?;
        self.resolve(id)
    }

    fn trusted(&self, user: &str) -> Vec<String> {
        let devices = self.core.machine.devices_of(user.to_owned());
        devices.into_iter().filter(|d| d.active && d.trusted).map(|d| d.curve25519).collect()
    }

    pub fn add_members(&self, conversation: &str, users: &[String]) -> Result<()> {
        if !self.encrypted_now(conversation)? {
            for user in users {
                let body = json!({ "userId": user });
                self.send("POST", &format!("api/conversations/{conversation}/members"), Some(body))?;
            }
            return self.host.refresh_conversations();
        }
        let mut devices = Vec::new();
        for user in users {
            self.host.refresh_directory(user.clone(), true)?;
            if self.awaits_approval(user) {
                return Err(FlowError::NeedsApproval);
            }
            let trusted = self.trusted(user);
            if trusted.is_empty() {
                return Err(FlowError::NoDevices);
            }
            devices.extend(trusted);
        }
        self.contested(conversation, || {
            let packages = self.claim(&devices)?;
            let absent: Vec<_> = users.iter().filter(|u| !packages.iter().any(|p| p.user_id == **u)).collect();
            if !absent.is_empty() {
                let friends: Vec<Person> = self.call("GET", "api/friends", None)?;
                let name = |u: &String| {
                    friends.iter().find(|f| f.user_id == *u).map_or_else(|| "Bir kişi".into(), |f| f.username.clone())
                };
                return Err(FlowError::NotReady { names: joined_names(absent.into_iter().map(name)) });
            }
            self.change(conversation, packages, Vec::new(), Vec::new())
        })
    }

    pub fn remove_member(&self, conversation: &str, user: &str) -> Result<()> {
        if !self.encrypted_now(conversation)? {
            self.send("DELETE", &format!("api/conversations/{conversation}/members/{user}"), None)?;
            return self.host.refresh_conversations();
        }
        self.contested(conversation, || {
            let leaves = self.groups().members(conversation.to_owned())?;
            let devices = leaves
                .into_iter()
                .filter(|l| l.user_id == user)
                .map(|l| GroupDevice { user_id: l.user_id, curve25519: l.curve25519 })
                .collect();
            self.change(conversation, Vec::new(), devices, vec![user.to_owned()])
        })
    }

    /// Ayrılan cihaz kendini ağaçtan çıkaramaz; kalanlar bir sonraki mesajdan önce anahtarı yeniler.
    pub fn leave(&self, conversation: &str) -> Result<()> {
        self.send("DELETE", &format!("api/conversations/{conversation}/members/{}", self.me()), None)?;
        self.forget(conversation)?;
        self.host.refresh_conversations()
    }

    pub fn forget(&self, conversation: &str) -> Result<()> {
        self.groups().forget(conversation.to_owned());
        self.save()
    }

    fn me(&self) -> String {
        self.core.machine.user_id()
    }

    fn encrypted_now(&self, id: &str) -> Result<bool> {
        if self.groups().is_encrypted(id.to_owned()) {
            return Ok(true);
        }
        match self.state(id) {
            Ok(state) if state.encrypted => self.sync().map(|_| true),
            Ok(_) | Err(FlowError::Refused { status: 404, .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Aynı anda başka bir commit kazanırsa güncel dönemin üstüne yeniden kurar.
    fn contested(&self, id: &str, step: impl Fn() -> Result<()>) -> Result<()> {
        let mut attempt = 0;
        loop {
            self.maintain(id, true)?;
            attempt += 1;
            match step() {
                Err(FlowError::Refused { status: 409, code }) if code == "stale_epoch" && attempt < ATTEMPTS => {
                    self.sync()?;
                }
                Ok(()) => return self.host.refresh_conversations(),
                Err(e) => return Err(e),
            }
        }
    }

    // ───────────── Üyelik bildirimi ─────────────

    fn people(&self, id: &str) -> Result<Vec<Person>> {
        let detail: Detail = self.call("GET", &format!("api/conversations/{id}"), None)?;
        let mut names = self.host.names()?;
        let mut changed = false;
        for p in &detail.members {
            changed |= names.insert(p.user_id.clone(), p.username.clone()).as_ref() != Some(&p.username);
        }
        if changed {
            self.host.remember_names(names)?;
        }
        Ok(detail.members)
    }

    /// İmzayla doğrulanmış her üyelik değişikliğini sohbete yazar: sunucu sessizce kimseyi ekletemez.
    fn note(&self, change: &GroupChange, created_at: Option<String>) -> Result<()> {
        tolerate(self.people(&change.conversation_id))?;
        let first = (change.generation, change.epoch) == (1, 1);
        let from_start =
            first && tolerate(self.state(&change.conversation_id))?.is_some_and(|state| state.from_start);
        let names = self.host.names()?;
        let me = self.me();
        let name = |user: &String| -> String {
            if *user == me {
                return "Sen".into();
            }
            names.get(user).cloned().unwrap_or_else(|| SOMEONE.into())
        };
        let Some(body) = describe(change, from_start, &me, name) else { return Ok(()) };
        self.host.note(GroupNotice {
            id: format!("notice:{}:{}:{}", change.conversation_id, change.generation, change.epoch),
            conversation_id: change.conversation_id.clone(),
            by_user_id: change.by.user_id.clone(),
            body,
            created_at,
        })
    }
}

fn new_id() -> Result<String> {
    let mut b: [u8; 16] =
        RustCrypto::default().random_array().map_err(|_| FlowError::Host { reason: "rastgele sayı üretilemedi".into() })?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]))
}

fn joined_names(names: impl Iterator<Item = String>) -> String {
    names.collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(", ")
}

fn describe(change: &GroupChange, from_start: bool, me: &str, name: impl Fn(&String) -> String) -> Option<String> {
    let list = |users: &[String]| users.iter().map(&name).collect::<Vec<_>>().join(", ");
    let by = name(&change.by.user_id);
    let mut lines = Vec::new();
    if change.epoch == 1 {
        if change.generation == 1 {
            lines.push(if from_start { FROM_START } else { SWITCHED }.to_owned());
        } else {
            lines.push(format!("Grubun şifrelemesi yeni anahtarla baştan kuruldu. Kuran: {by}."));
        }
        if change.joined {
            lines.push(format!("Gruptakiler: {}.", roster(change, me, &name)));
        }
    } else if change.joined {
        lines.push(format!("Bu cihaz gruba katıldı; önceki mesajlar burada görünmez. Ekleyen: {by}."));
        lines.push(format!("Gruptakiler: {}.", roster(change, me, &name)));
    } else {
        if !change.users_added.is_empty() {
            lines.push(format!("Gruba katılan: {}. Ekleyen: {by}.", list(&change.users_added)));
        }
        if !change.users_removed.is_empty() {
            lines.push(format!("Artık grupta olmayan: {}. Anahtarı yenileyen: {by}.", list(&change.users_removed)));
        }
        // Çıkarılıp aynı anda geri eklenen cihaz yalnızca yeniden bağlanmıştır.
        let devices = |from: &[GroupDevice], other: &[GroupDevice], people: &[String]| {
            let users = from.iter().filter(|d| !other.contains(d) && !people.contains(&d.user_id));
            users.map(|d| d.user_id.clone()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>()
        };
        let fresh = devices(&change.added, &change.removed, &change.users_added);
        if !fresh.is_empty() {
            lines.push(format!("Yeni cihazı eklenen: {}. Ekleyen: {by}.", list(&fresh)));
        }
        let gone = devices(&change.removed, &change.added, &change.users_removed);
        if !gone.is_empty() {
            lines.push(format!("Cihazı çıkarılan: {}. Çıkaran: {by}.", list(&gone)));
        }
    }
    (!lines.is_empty()).then(|| lines.join(" "))
}

fn roster(change: &GroupChange, me: &str, name: impl Fn(&String) -> String) -> String {
    let users: BTreeSet<_> = change.added.iter().map(|d| &d.user_id).filter(|u| *u != me).collect();
    std::iter::once("Sen".to_owned()).chain(users.into_iter().map(name)).collect::<Vec<_>>().join(", ")
}

/// Android'in kullandığı biçim; masaüstü ve iPhone `GroupCore`'u doğrudan kullanır.
#[derive(uniffi::Object)]
pub struct GroupEngine {
    core: GroupCore,
    host: Arc<dyn GroupHost>,
}

#[uniffi::export]
impl GroupEngine {
    #[uniffi::constructor]
    pub fn new(
        machine: Arc<CryptoMachine>,
        groups: Arc<GroupMachine>,
        key: Vec<u8>,
        host: Arc<dyn GroupHost>,
    ) -> Arc<Self> {
        Arc::new(Self { core: GroupCore::new(machine, groups, key), host })
    }

    pub fn publish_key_packages(&self) -> Result<()> {
        self.flow().publish_key_packages()
    }

    pub fn sync(&self) -> Result<Vec<String>> {
        self.flow().sync()
    }

    pub fn save(&self) -> Result<()> {
        self.flow().save()
    }

    pub fn is_encrypted(&self, conversation_id: String) -> bool {
        self.core.groups.is_encrypted(conversation_id)
    }

    pub fn may_call(&self, conversation_id: String, user_id: String) -> bool {
        self.core.groups.may_call(conversation_id, user_id)
    }

    pub fn open(
        &self,
        sender_id: String,
        conversation_id: String,
        message_id: String,
        content: String,
    ) -> Result<OpenedItem> {
        self.flow().open(&sender_id, &conversation_id, &message_id, &content)
    }

    pub fn send(&self, item: Item, post: Arc<dyn GroupPost>) -> Result<String> {
        self.flow().post(&item, |content| post.post(content.to_owned()))
    }

    pub fn security(&self, conversation_id: String) -> Result<GroupSecurityView> {
        self.flow().security(&conversation_id)
    }

    pub fn create(&self, name: String, user_ids: Vec<String>, pomodoro: bool) -> Result<String> {
        self.flow().create(&name, &user_ids, pomodoro)
    }

    pub fn encrypt(&self, conversation_id: String) -> Result<()> {
        self.flow().encrypt(&conversation_id)
    }

    pub fn reset(&self, conversation_id: String) -> Result<()> {
        self.flow().reset(&conversation_id)
    }

    pub fn add_members(&self, conversation_id: String, user_ids: Vec<String>) -> Result<()> {
        self.flow().add_members(&conversation_id, &user_ids)
    }

    pub fn remove_member(&self, conversation_id: String, user_id: String) -> Result<()> {
        self.flow().remove_member(&conversation_id, &user_id)
    }

    pub fn leave(&self, conversation_id: String) -> Result<()> {
        self.flow().leave(&conversation_id)
    }

    pub fn forget(&self, conversation_id: String) -> Result<()> {
        self.flow().forget(&conversation_id)
    }

    pub fn recheck(&self) {
        self.core.recheck();
    }

    pub fn add_own_devices(&self) {
        self.flow().add_own_devices();
    }
}

impl GroupEngine {
    fn flow(&self) -> GroupFlow<'_> {
        self.core.with(self.host.as_ref())
    }
}
