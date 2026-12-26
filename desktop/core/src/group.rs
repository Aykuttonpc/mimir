//! Şifreli gruplar (ADR-028): anahtar paketleri, commit sırası, davetler, üyelik ve gönderme.
//! Durumu değiştiren her adım önce diske yazılır, sonra ağa çıkar.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, Instant};

use mimir_crypto::{
    group_header, ClaimedPackage, GroupChange, GroupDevice, GroupError, Item, LeafStatus, OpenedItem, OutgoingCommit,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::{now_ms, parse_ms};
use crate::client::{Pending, Session};
use crate::store::{Row, Stored};
use crate::{Client, Error, Result, SyncResult};

const POOL: u32 = 30;
const POOL_LOW: u32 = 10;
/// Grubun üye ve cihaz listesi yazarken en fazla bu kadar eski olabilir.
const CHECK_TTL: Duration = Duration::from_secs(60);
const ATTEMPTS: usize = 4;
const NAMES: &str = "groupNames";
const SWITCHED: &str = "Bundan sonraki mesajlar uçtan uca şifreli. Önceki mesajlar şifresiz gönderildi.";

type Position = (u32, u64);

/// Yalnızca bellekte: yeniden açılışta hepsi sunucudan öğrenilir.
#[derive(Default)]
pub(crate) struct GroupSync {
    acked: HashMap<String, Position>,
    checked: HashMap<String, Instant>,
    /// Daveti, onaylanmamış bir cihaz yüzünden bekleyen gruplar.
    waiting: BTreeSet<String>,
    /// Cihazı onay bekleyen kişiler.
    blocked: BTreeSet<String>,
    draining: bool,
    /// Gönderirken yapılan eşitlemede gelen mesajlar; bir sonraki `sync` bildirir.
    pub(crate) carried: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupBlocker {
    pub username: String,
    /// Boşsa kişinin hiç cihazı yoktur.
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupMember {
    pub user_id: String,
    pub username: String,
    /// Grubun mesajlarını okuyabilen cihaz sayısı.
    pub devices: u32,
    pub needs_approval: bool,
}

#[derive(Debug, Clone, Serialize)]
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
struct State {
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
    role: String,
}

pub(crate) fn is_group_envelope(content: &str) -> bool {
    content.starts_with("mimir-e2ee:g1:")
}

/// Sunucunun kesin reddi: aynı istek yinelenirse sonuç değişmez.
fn settled(error: &Error) -> bool {
    matches!(error, Error::Refused(status, _) if (400..500).contains(status) && ![401, 408, 429].contains(status))
}

/// Tek bir grubun reddedilen isteği bütün eşitlemeyi durdurmasın.
fn tolerate<T>(outcome: Result<T>) -> Result<Option<T>> {
    match outcome {
        Ok(value) => Ok(Some(value)),
        Err(Error::Refused(..) | Error::Group(_) | Error::NeedsApproval) => Ok(None),
        Err(e) => Err(e),
    }
}

impl Client {
    pub(crate) fn save_groups(&self, session: &Session) -> Result<()> {
        let changes = session.groups.changes(self.store.key())?;
        if !changes.parts.is_empty() {
            self.store.save_parts(&changes.parts)?;
            session.groups.changes_saved(changes.revision);
        }
        Ok(())
    }

    /// Bu cihazın gruplara eklenebilmesi için paket havuzunu tamamlar.
    pub(crate) fn publish_key_packages(&self, session: &Session) -> Result<()> {
        let groups = &session.groups;
        let stock: PackageCount = match self.api.call("GET", "api/mls/key-packages/count", None) {
            Ok(stock) => stock,
            // Eski sunucu grupları henüz şifrelemiyor.
            Err(Error::Refused(..)) => return Ok(()),
            Err(e) => return Err(e),
        };
        groups.rotate_key_packages(stock.has_last_resort)?;
        let ready = groups.unpublished_key_packages().iter().filter(|p| !p.last_resort).count() as u32;
        if stock.count + ready < POOL_LOW {
            groups.generate_key_packages(POOL - stock.count - ready)?;
        }
        // Özel yarısı saklanmadan yüklenen paketle gelen davet açılamazdı.
        self.save_groups(session)?;
        let fresh = groups.unpublished_key_packages();
        if fresh.is_empty() {
            return Ok(());
        }
        let packages: Vec<_> = fresh
            .iter()
            .map(|p| json!({ "id": p.id, "content": p.content, "lastResort": p.last_resort }))
            .collect();
        if tolerate(self.api.send("POST", "api/mls/key-packages", Some(json!({ "packages": packages }))))?.is_some() {
            groups.mark_key_packages_published(fresh.into_iter().map(|p| p.id).collect());
            self.save_groups(session)?;
        }
        Ok(())
    }

    // ───────────── Eşitleme ─────────────

    /// Sıra önemli: grup durumu mesajlardan önce okunur ama sonra uygulanır. Böylece kuyruktaki
    /// eski dönem mesajları anahtarı silinmeden, çevrilmeden önceki düz mesajlar da okunur.
    pub(crate) fn sync_all(&self, session: &Session, result: &mut SyncResult) -> Result<()> {
        {
            let mut sync = self.group_sync.lock().unwrap();
            sync.waiting.clear();
            sync.blocked.clear();
        }
        let before = session.groups.conversations();
        let listed: Vec<Listed> = match self.api.call("GET", "api/mls/groups", None) {
            Ok(list) => list,
            Err(Error::Refused(400 | 404, _)) => return self.drain(session, result),
            Err(e) => return Err(e),
        };
        self.drain(session, result)?;
        for group in &listed {
            session.groups.pin_encrypted(group.conversation_id.clone());
            tolerate(self.follow(session, group))?;
        }
        for id in before.iter().filter(|id| !listed.iter().any(|g| g.conversation_id == **id)) {
            session.groups.forget(id.clone());
        }
        self.save_groups(session)?;
        for id in session.groups.pending_conversations() {
            tolerate(self.resolve(session, &id))?;
        }
        for user in &self.group_sync.lock().unwrap().blocked {
            if !result.blocked.contains(user) {
                result.blocked.push(user.clone());
            }
        }
        Ok(())
    }

    pub(crate) fn sync_quietly(&self, session: &Session) -> Result<()> {
        let mut result = SyncResult::default();
        let outcome = self.sync_all(session, &mut result);
        self.group_sync.lock().unwrap().carried += result.received;
        outcome
    }

    fn follow(&self, session: &Session, group: &Listed) -> Result<()> {
        let id = &group.conversation_id;
        if self.creating(session, id) {
            tolerate(self.resolve(session, id))?;
        }
        if self.position(session, id).is_none_or(|(generation, _)| generation < group.generation) || !group.joined {
            self.take_welcomes(session)?;
        }
        if self.group_sync.lock().unwrap().waiting.contains(id) {
            return Ok(());
        }
        let current = self.position(session, id).filter(|(generation, _)| *generation == group.generation);
        match current {
            Some(_) if group.joined => self.catch_up(session, id, group.epoch)?,
            // Bir üye onu yeniden ekleyene kadar bu anahtarla yazılamaz.
            Some((_, epoch)) if epoch <= group.epoch => session.groups.mark_rejoining(id.clone()),
            None if group.joined => self.ask_rejoin(session, id)?,
            _ => {}
        }
        self.save_groups(session)?;
        self.acknowledge(session, id)
    }

    fn position(&self, session: &Session, id: &str) -> Option<Position> {
        session.groups.epoch(id.to_owned()).map(|e| (e.generation, e.epoch))
    }

    fn creating(&self, session: &Session, id: &str) -> bool {
        session.groups.pending_commit(id.to_owned()).is_some_and(|out| out.epoch == 0)
    }

    fn acknowledge(&self, session: &Session, id: &str) -> Result<()> {
        let Some((generation, epoch)) = self.position(session, id) else { return Ok(()) };
        if self.group_sync.lock().unwrap().acked.get(id) == Some(&(generation, epoch)) {
            return Ok(());
        }
        let body = json!({ "generation": generation, "epoch": epoch });
        if tolerate(self.api.send("POST", &format!("api/mls/{id}/ack"), Some(body)))?.is_some() {
            self.group_sync.lock().unwrap().acked.insert(id.to_owned(), (generation, epoch));
        }
        Ok(())
    }

    fn ask_rejoin(&self, session: &Session, id: &str) -> Result<()> {
        session.groups.mark_rejoining(id.to_owned());
        self.save_groups(session)?;
        tolerate(self.api.send("POST", &format!("api/mls/{id}/rejoin"), None)).map(|_| ())
    }

    /// Sıradaki commit'leri `target` dönemine kadar uygular.
    fn catch_up(&self, session: &Session, id: &str, target: u64) -> Result<()> {
        while let Some((generation, local)) = self.position(session, id).filter(|(_, epoch)| *epoch < target) {
            let path = format!("api/mls/{id}/commits?generation={generation}&after={local}");
            let page: Vec<Commit> = self.api.call("GET", &path, None)?;
            let mut moved = false;
            for commit in page.into_iter().take_while(|c| c.epoch < target) {
                match session.groups.apply_commit(id.to_owned(), generation, commit.epoch, commit.content) {
                    Ok(Some(change)) => {
                        self.note(session, &change, parse_ms(&commit.created_at))?;
                        moved = true;
                    }
                    Ok(None) => {}
                    Err(_) => {
                        moved = false;
                        break;
                    }
                }
            }
            self.save_groups(session)?;
            if !moved {
                // Eksik ya da bozuk commit: bu dönemden sonrası hiçbir zaman açılamaz.
                self.ask_rejoin(session, id)?;
                return Err(GroupError::MissedCommits.into());
            }
        }
        Ok(())
    }

    fn take_welcomes(&self, session: &Session) -> Result<()> {
        let welcomes: Vec<Welcome> = self.api.call("GET", "api/mls/welcomes", None)?;
        for welcome in welcomes {
            match self.accept_welcome(session, &welcome) {
                Ok(change) => {
                    self.note(session, &change, parse_ms(&welcome.created_at))?;
                    self.save_groups(session)?;
                    tolerate(self.api.send("DELETE", &format!("api/mls/welcomes/{}", welcome.id), None))?;
                    self.acknowledge(session, &welcome.conversation_id)?;
                }
                Err(Error::NeedsApproval) => {
                    self.group_sync.lock().unwrap().waiting.insert(welcome.conversation_id);
                }
                Err(Error::Group(_)) => {
                    tolerate(self.api.send("DELETE", &format!("api/mls/welcomes/{}", welcome.id), None))?;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn accept_welcome(&self, session: &Session, welcome: &Welcome) -> Result<GroupChange> {
        let id = &welcome.conversation_id;
        let join = || session.groups.join(id.clone(), welcome.generation, welcome.content.clone());
        let mut outcome = join();
        // Sunucu bizi yeniden ekletmiş ama yerelde istek kaydı yok: eskisi bırakılır.
        if outcome == Err(GroupError::AlreadyMember)
            && self.position(session, id).is_some_and(|local| local < (welcome.generation, welcome.epoch))
        {
            session.groups.mark_rejoining(id.clone());
            outcome = join();
        }
        if !matches!(outcome, Err(GroupError::UnknownDevice | GroupError::UntrustedDevice)) {
            return Ok(outcome?);
        }
        let members = self.state(id)?.members;
        for user in &members {
            self.refresh_quietly(session, user, true)?;
        }
        match join() {
            Err(GroupError::UntrustedDevice) => {
                let waiting = members.into_iter().filter(|user| self.awaits_approval(session, user));
                self.group_sync.lock().unwrap().blocked.extend(waiting);
                Err(Error::NeedsApproval)
            }
            other => Ok(other?),
        }
    }

    /// Gruptan ayrılmış birinin rehberi okunamayabilir; bu, kuyruğu durdurmamalı.
    fn refresh_quietly(&self, session: &Session, user: &str, force: bool) -> Result<()> {
        tolerate(self.refresh_directory(session, user, force)).map(|_| ())
    }

    fn awaits_approval(&self, session: &Session, user: &str) -> bool {
        session.machine.devices_of(user.to_owned()).iter().any(|d| d.active && !d.trusted)
    }

    pub(crate) fn drain(&self, session: &Session, result: &mut SyncResult) -> Result<()> {
        self.group_sync.lock().unwrap().draining = true;
        let outcome = self.drain_pages(session, result);
        self.group_sync.lock().unwrap().draining = false;
        outcome
    }

    pub(crate) fn open_group(&self, session: &Session, row: &Pending) -> Result<OpenedItem> {
        let id = &row.conversation_id;
        let header = group_header(&row.content).ok_or(GroupError::InvalidMessage)?;
        let missing = || self.position(session, id).is_none_or(|(generation, _)| generation < header.generation);
        if missing() && !session.machine.is_direct(id.clone()) {
            if self.creating(session, id) {
                tolerate(self.resolve(session, id))?;
            }
            if missing() && !self.group_sync.lock().unwrap().waiting.contains(id) {
                self.take_welcomes(session)?;
            }
            if self.group_sync.lock().unwrap().waiting.contains(id) {
                return Err(Error::NeedsApproval);
            }
        }
        if self.position(session, id).is_some_and(|(g, epoch)| g == header.generation && epoch < header.epoch) {
            if let Err(e) = self.catch_up(session, id, header.epoch) {
                return Err(if settled(&e) { GroupError::MissedCommits.into() } else { e });
            }
            self.acknowledge(session, id)?;
        }

        let open =
            || session.groups.open(row.sender_id.clone(), id.clone(), row.id.clone(), row.content.clone());
        let mut outcome = open();
        if matches!(outcome, Err(GroupError::UnknownDevice | GroupError::UntrustedDevice)) {
            let force = matches!(outcome, Err(GroupError::UnknownDevice));
            self.refresh_quietly(session, &row.sender_id, force)?;
            outcome = open();
        }
        if matches!(outcome, Err(GroupError::UntrustedDevice)) {
            self.group_sync.lock().unwrap().blocked.insert(row.sender_id.clone());
            return Err(Error::NeedsApproval);
        }
        Ok(outcome?)
    }

    // ───────────── Commit ─────────────

    /// Diskte bekleyen commit'i gönderir. Yanıt kaybolduysa aynı kimlikle yinelenir; sunucu
    /// aynı commit'i ikinci kez uygulamaz.
    fn resolve(&self, session: &Session, id: &str) -> Result<()> {
        let Some(out) = session.groups.pending_commit(id.to_owned()) else { return Ok(()) };
        let reply = self.submit(&out);
        if let Err(e) = reply {
            if settled(&e) {
                session.groups.commit_rejected(id.to_owned())?;
                self.save_groups(session)?;
            }
            return Err(e);
        }
        if out.epoch == 0 && !self.group_sync.lock().unwrap().draining {
            // Çevrilmeden önce gelen düz mesajlar, grup sabitlenmeden okunmalı.
            let mut result = SyncResult::default();
            let outcome = self.drain(session, &mut result);
            self.group_sync.lock().unwrap().carried += result.received;
            outcome?;
        }
        if session.groups.pending_commit(id.to_owned()).is_some_and(|p| p.id == out.id) {
            let change = session.groups.commit_accepted(id.to_owned(), out.id)?;
            self.note(session, &change, now_ms())?;
            self.save_groups(session)?;
        }
        self.acknowledge(session, id)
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
        self.api.send("POST", &format!("api/mls/{}/commits", out.conversation_id), Some(body)).map(|_| ())
    }

    fn claim(&self, devices: &[String]) -> Result<Vec<ClaimedPackage>> {
        if devices.is_empty() {
            return Ok(Vec::new());
        }
        let found: Vec<Package> =
            self.api.call("POST", "api/mls/key-packages/claim", Some(json!({ "devices": devices })))?;
        Ok(found
            .into_iter()
            .map(|p| ClaimedPackage { user_id: p.user_id, curve25519: p.curve25519, content: p.content })
            .collect())
    }

    fn change(
        &self,
        session: &Session,
        id: &str,
        packages: Vec<ClaimedPackage>,
        remove: Vec<GroupDevice>,
        left: Vec<String>,
    ) -> Result<()> {
        let commit = uuid::Uuid::new_v4().to_string();
        session.groups.prepare_change(commit, id.to_owned(), packages, remove, left)?;
        self.save_groups(session)?;
        self.resolve(session, id)
    }

    fn state(&self, id: &str) -> Result<State> {
        self.api.call("GET", &format!("api/mls/{id}"), None)
    }

    // ───────────── Gönderme ─────────────

    pub(crate) fn post_to_group<T>(
        &self,
        session: &Session,
        item: Item,
        post: impl Fn(&str) -> Result<T>,
    ) -> Result<T> {
        let id = item.conversation_id.clone();
        let mut last = Error::GroupNotJoined;
        for attempt in 0..ATTEMPTS {
            self.maintain(session, &id, attempt > 0)?;
            let content = match session.groups.seal(item.clone()) {
                Ok(content) => content,
                Err(GroupError::UntrustedDevice) => return Err(Error::NeedsApproval),
                Err(GroupError::NoGroup) => return Err(Error::GroupNotJoined),
                Err(e @ (GroupError::StaleDevice | GroupError::CommitPending)) => {
                    last = e.into();
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            self.save_groups(session)?;
            match post(&content) {
                Err(Error::Refused(409, code))
                    if ["stale_epoch", "rekey_required", "not_in_group"].contains(&code.as_str()) =>
                {
                    self.sync_quietly(session)?;
                    last = Error::Refused(409, code);
                }
                outcome => return outcome,
            }
        }
        Err(last)
    }

    /// Yazmadan önce ağacı üye listesine uydurur: ayrılan ve silinen cihaz çıkar, üyelerin
    /// güvenilen yeni cihazları girer. Sunucunun listesine bakarak yeni kişi hiç eklenmez.
    fn maintain(&self, session: &Session, id: &str, force: bool) -> Result<()> {
        let groups = &session.groups;
        let recent = self.group_sync.lock().unwrap().checked.get(id).is_some_and(|t| t.elapsed() < CHECK_TTL);
        let pending = groups.pending_commit(id.to_owned()).is_some();
        if recent && !force && !pending && self.position(session, id).is_some() {
            return Ok(());
        }
        if pending {
            tolerate(self.resolve(session, id))?;
        }
        let mut state = self.state(id)?;
        let current = |state: &State| {
            state.joined && self.position(session, id) == Some((state.generation, state.epoch))
        };
        if !current(&state) {
            self.sync_quietly(session)?;
            state = self.state(id)?;
        }
        if !state.encrypted || !state.joined || self.position(session, id).is_none() {
            let waiting = self.group_sync.lock().unwrap().waiting.contains(id);
            return Err(if waiting { Error::NeedsApproval } else { Error::GroupNotJoined });
        }

        let changed: BTreeSet<_> =
            state.missing.iter().chain(&state.rejoining).chain(&state.gone).map(|d| &d.user_id).collect();
        for user in changed {
            self.refresh_quietly(session, user, true)?;
        }
        let rejoining: Vec<_> = state.rejoining.iter().map(|d| d.curve25519.clone()).collect();
        let plan = || groups.plan(id.to_owned(), state.members.clone(), rejoining.clone());
        let mut todo = plan()?;
        // Beklenmeyen çıkarma ve onay bekleyen cihaz, rehberimizin eskimesinden de olabilir.
        let surprising = todo.remove.iter().filter(|d| {
            state.members.contains(&d.user_id) && !rejoining.contains(&d.curve25519)
        });
        let doubtful: BTreeSet<_> =
            surprising.map(|d| (d.user_id.clone(), true)).chain(todo.waiting.iter().map(|d| (d.user_id.clone(), false))).collect();
        if !doubtful.is_empty() {
            for (user, force) in &doubtful {
                self.refresh_quietly(session, user, *force)?;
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
                .collect();
            let outcome = match self.change(session, id, packages, todo.remove.clone(), left.clone()) {
                Err(Error::Group(GroupError::InvalidPackage | GroupError::UntrustedDevice | GroupError::UnknownDevice)) => {
                    // Bozuk paket yalnızca kendi sahibini dışarıda bırakır, grubu durdurmaz.
                    if todo.remove.is_empty() && !todo.refresh {
                        Ok(())
                    } else {
                        self.change(session, id, Vec::new(), todo.remove, left)
                    }
                }
                other => other,
            };
            if tolerate(outcome)?.is_none() {
                // Dönemi başkası kazandı; sıradaki deneme onun üstüne kurar.
                return self.sync_quietly(session);
            }
        }
        self.group_sync.lock().unwrap().checked.insert(id.to_owned(), Instant::now());
        Ok(())
    }

    /// Yeni onaylanan kendi cihazımız ya da yeni güvenilen biri sıradaki mesajı beklemesin.
    pub(crate) fn recheck_groups(&self) {
        self.group_sync.lock().unwrap().checked.clear();
    }

    pub(crate) fn add_own_devices(&self, session: &Session) {
        self.recheck_groups();
        for id in session.groups.conversations() {
            let _ = self.maintain(session, &id, true);
        }
    }

    // ───────────── Kullanıcının kararları ─────────────

    pub fn group_security(&self, conversation: &str) -> Result<GroupSecurityView> {
        let _guard = self.lock();
        let session = self.session()?;
        let people = self.people(conversation)?;
        let admin = people.iter().any(|p| p.user_id == session.me.id && p.role != "Member");
        let pinned = session.groups.is_encrypted(conversation.to_owned());
        let state = match self.state(conversation) {
            Ok(state) => Some(state),
            Err(Error::Refused(404, _)) => None,
            Err(e) => return Err(e),
        };
        let encrypted = pinned || state.as_ref().is_some_and(|s| s.encrypted);
        let leaves = session.groups.members(conversation.to_owned()).unwrap_or_default();
        let joined = encrypted && !leaves.is_empty() && state.as_ref().is_some_and(|s| s.joined);
        let members = people
            .iter()
            .map(|p| GroupMember {
                user_id: p.user_id.clone(),
                username: p.username.clone(),
                devices: leaves.iter().filter(|l| l.user_id == p.user_id).count() as u32,
                needs_approval: self.awaits_approval(&session, &p.user_id)
                    || leaves.iter().any(|l| l.user_id == p.user_id && l.status == LeafStatus::Waiting && !is_me(&session, &l.curve25519)),
            })
            .collect();
        let ready = state.as_ref().is_some_and(|s| s.ready);
        let blockers: Vec<_> = state
            .iter()
            .flat_map(|s| &s.blockers)
            .map(|b| GroupBlocker { username: b.username.clone(), label: b.label.clone() })
            .collect();
        let text = if joined {
            SWITCHED.to_owned()
        } else if encrypted {
            Error::GroupNotJoined.to_string()
        } else if state.is_none() {
            "Uçtan uca şifreli değil. Sunucu grup şifrelemesini henüz desteklemiyor.".to_owned()
        } else if ready {
            "Uçtan uca şifreli değil. Bütün üyeler hazır; grubun yöneticisi şifrelemeyi açabilir.".to_owned()
        } else {
            let names: BTreeSet<_> = blockers.iter().map(|b| b.username.as_str()).collect();
            let names = names.into_iter().collect::<Vec<_>>().join(", ");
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

    /// Grubu geri dönüşsüz olarak şifreliye çevirir. Bütün üyelerin bütün cihazları güvenilir olmalı.
    pub fn encrypt_group(&self, conversation: &str) -> Result<()> {
        let _guard = self.lock();
        let session = self.session()?;
        self.sync_quietly(&session)?;
        let state = self.state(conversation)?;
        if state.encrypted {
            return Ok(());
        }
        if !state.ready {
            return Err(not_ready(state.blockers.into_iter().map(|b| b.username)));
        }
        let mut devices = Vec::new();
        for user in &state.members {
            self.refresh_directory(&session, user, true)?;
            if self.awaits_approval(&session, user) {
                return Err(Error::NeedsApproval);
            }
            devices.extend(self.trusted(&session, user));
        }
        let packages = self.claim(&devices)?;
        if packages.len() != devices.len() {
            return Err(Error::Refused(409, "device_list_changed".into()));
        }
        self.found(&session, conversation, 1, packages)
    }

    /// Anahtarı kimsede kalmayan ya da bozulan grubu yeni anahtarla baştan kurar.
    pub fn reset_group(&self, conversation: &str) -> Result<()> {
        let _guard = self.lock();
        let session = self.session()?;
        self.sync_quietly(&session)?;
        let state = self.state(conversation)?;
        if !state.encrypted || !state.can_reset {
            return Err(Error::Refused(403, String::new()));
        }
        let mut devices = Vec::new();
        for user in &state.members {
            self.refresh_quietly(&session, user, true)?;
            devices.extend(self.trusted(&session, user));
        }
        let packages = self.claim(&devices)?;
        self.found(&session, conversation, state.generation + 1, packages)
    }

    fn found(&self, session: &Session, id: &str, generation: u32, packages: Vec<ClaimedPackage>) -> Result<()> {
        let commit = uuid::Uuid::new_v4().to_string();
        session.groups.prepare_create(commit, id.to_owned(), generation, packages)?;
        self.save_groups(session)?;
        self.resolve(session, id)
    }

    fn trusted(&self, session: &Session, user: &str) -> Vec<String> {
        let devices = session.machine.devices_of(user.to_owned());
        devices.into_iter().filter(|d| d.active && d.trusted).map(|d| d.curve25519).collect()
    }

    pub fn add_members(&self, conversation: &str, users: &[String]) -> Result<()> {
        let _guard = self.lock();
        let session = self.session()?;
        if !self.encrypted_now(&session, conversation)? {
            for user in users {
                let body = json!({ "userId": user });
                self.api.send("POST", &format!("api/conversations/{conversation}/members"), Some(body))?;
            }
            return self.load_conversations(&session).map(|_| ());
        }
        let mut devices = Vec::new();
        for user in users {
            self.refresh_directory(&session, user, true)?;
            if self.awaits_approval(&session, user) {
                return Err(Error::NeedsApproval);
            }
            let trusted = self.trusted(&session, user);
            if trusted.is_empty() {
                return Err(Error::NoDevices);
            }
            devices.extend(trusted);
        }
        self.contested(&session, conversation, || {
            let packages = self.claim(&devices)?;
            let absent: Vec<_> = users.iter().filter(|u| !packages.iter().any(|p| p.user_id == **u)).collect();
            if !absent.is_empty() {
                let names = self.friends()?;
                return Err(not_ready(absent.into_iter().map(|u| {
                    names.iter().find(|f| f.user_id == *u).map_or_else(|| "Bir kişi".into(), |f| f.username.clone())
                })));
            }
            self.change(&session, conversation, packages, Vec::new(), Vec::new())
        })
    }

    pub fn remove_member(&self, conversation: &str, user: &str) -> Result<()> {
        let _guard = self.lock();
        let session = self.session()?;
        if !self.encrypted_now(&session, conversation)? {
            self.api.send("DELETE", &format!("api/conversations/{conversation}/members/{user}"), None)?;
            return self.load_conversations(&session).map(|_| ());
        }
        self.contested(&session, conversation, || {
            let leaves = session.groups.members(conversation.to_owned())?;
            let devices = leaves
                .into_iter()
                .filter(|l| l.user_id == user)
                .map(|l| GroupDevice { user_id: l.user_id, curve25519: l.curve25519 })
                .collect();
            self.change(&session, conversation, Vec::new(), devices, vec![user.to_owned()])
        })
    }

    /// Ayrılan cihaz kendini ağaçtan çıkaramaz; kalanlar bir sonraki mesajdan önce anahtarı yeniler.
    pub fn leave_group(&self, conversation: &str) -> Result<()> {
        let _guard = self.lock();
        let session = self.session()?;
        self.api.send("DELETE", &format!("api/conversations/{conversation}/members/{}", session.me.id), None)?;
        session.groups.forget(conversation.to_owned());
        self.save_groups(&session)?;
        self.load_conversations(&session).map(|_| ())
    }

    fn encrypted_now(&self, session: &Session, id: &str) -> Result<bool> {
        if session.groups.is_encrypted(id.to_owned()) {
            return Ok(true);
        }
        match self.state(id) {
            Ok(state) if state.encrypted => self.sync_quietly(session).map(|_| true),
            Ok(_) | Err(Error::Refused(404, _)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Aynı anda başka bir commit kazanırsa güncel dönemin üstüne yeniden kurar.
    fn contested(&self, session: &Session, id: &str, step: impl Fn() -> Result<()>) -> Result<()> {
        let mut attempt = 0;
        loop {
            self.maintain(session, id, true)?;
            attempt += 1;
            match step() {
                Err(Error::Refused(409, code)) if code == "stale_epoch" && attempt < ATTEMPTS => {
                    self.sync_quietly(session)?
                }
                Ok(()) => return self.load_conversations(session).map(|_| ()),
                Err(e) => return Err(e),
            }
        }
    }

    // ───────────── Üyelik bildirimi ─────────────

    fn people(&self, id: &str) -> Result<Vec<Person>> {
        let detail: Detail = self.api.call("GET", &format!("api/conversations/{id}"), None)?;
        let mut names: BTreeMap<String, String> = self.store.get(NAMES)?.unwrap_or_default();
        let count = names.len();
        names.extend(detail.members.iter().map(|p| (p.user_id.clone(), p.username.clone())));
        if names.len() != count {
            self.store.put(NAMES, &names)?;
        }
        Ok(detail.members)
    }

    /// İmzayla doğrulanmış her üyelik değişikliğini sohbete yazar: sunucu sessizce kimseyi
    /// ekletemez. Kimlik dönemden türer, yeniden işlenen commit ikinci satır oluşturmaz.
    fn note(&self, session: &Session, change: &GroupChange, at: i64) -> Result<()> {
        tolerate(self.people(&change.conversation_id))?;
        let names: BTreeMap<String, String> = self.store.get(NAMES)?.unwrap_or_default();
        let name = |user: &String| -> String {
            if *user == session.me.id {
                return "Sen".into();
            }
            names.get(user).cloned().unwrap_or_else(|| "Adı bilinmeyen biri".into())
        };
        let Some(body) = describe(change, &session.me.id, name) else { return Ok(()) };
        let id = format!("notice:{}:{}:{}", change.conversation_id, change.generation, change.epoch);
        self.store.save(&Row {
            id,
            conversation: change.conversation_id.clone(),
            created_at_ms: if at > 0 { at } else { now_ms() },
            unread: false,
            data: Stored {
                sender: change.by.user_id.clone(),
                body,
                status: "notice".into(),
                edited: false,
                written_at_ms: at,
            },
        })
    }
}

fn is_me(session: &Session, curve: &str) -> bool {
    session.machine.identity_keys().curve25519 == curve
}

fn not_ready(names: impl Iterator<Item = String>) -> Error {
    let names: BTreeSet<_> = names.collect();
    Error::GroupNotReady(names.into_iter().collect::<Vec<_>>().join(", "))
}

fn describe(change: &GroupChange, me: &str, name: impl Fn(&String) -> String) -> Option<String> {
    let list = |users: &[String]| users.iter().map(&name).collect::<Vec<_>>().join(", ");
    let by = name(&change.by.user_id);
    let mut lines = Vec::new();
    if change.epoch == 1 {
        if change.generation == 1 {
            lines.push(SWITCHED.to_owned());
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
