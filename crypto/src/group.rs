//! Grup mesajlarının MLS durum makinesi (ADR-028).
//!
//! Ağ ve disk işi yapmaz: istemci `changes` ile verilen parçaları yazar, sonra
//! gönderir. Kimlik ve güven `CryptoMachine`'den okunur, burada ikinci kez tutulmaz.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use chacha20poly1305::aead::{Aead, KeyInit, Payload as Sealed};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::*;
use openmls_rust_crypto::{MemoryStorage, RustCrypto};
use openmls_traits::signatures::{Signer, SignerError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vodozemac::{base64_decode, base64_encode};

use crate::machine::State as Identity;
use crate::protocol::{normalize, Item, ItemKind, OpenedItem};
use crate::{CryptoMachine, PICKLE_KEY_LEN};

const WIRE_PREFIX: &str = "mimir-e2ee:g1:";
const SUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519;

/// Mesaj boyu sunucuya bu adımlarla görünür.
const PADDING: usize = 128;
/// Eşitleme yarışlarında geç kalan mesaj çözülebilsin diye tutulan eski dönemler.
const PAST_EPOCHS: usize = 3;
/// Bozuk ya da kötü niyetli girdinin belleği doldurmasını önler.
const MAX_INPUT: usize = 2 * 1024 * 1024;

const DAY: i64 = 24 * 60 * 60 * 1000;
/// Bu süre commit yapmayan cihaz kendi anahtarını yeniler.
const REFRESH_AFTER: i64 = 7 * DAY;
const LAST_RESORT_AGE: i64 = 30 * DAY;
/// Paketin MLS ömrü 84 gün; ondan sonra kimse bununla ekleyemez.
const PACKAGE_AGE: i64 = 90 * DAY;

const STATE_VERSION: u8 = 1;
const KEYS_PART: &str = "keys";

type Entries = BTreeMap<Vec<u8>, Vec<u8>>;
type Result<T> = std::result::Result<T, GroupError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum GroupError {
    #[error("grubun anahtarı bu cihazda yok")]
    NoGroup,
    #[error("grup bu cihazda zaten kurulu")]
    AlreadyMember,
    #[error("sonucu beklenen bir üyelik değişikliği var")]
    CommitPending,
    #[error("önce eksik üyelik değişiklikleri işlenmeli")]
    MissedCommits,
    #[error("mesaj bu cihaz gruba katılmadan önce yazılmış")]
    BeforeJoin,
    #[error("grupta onay bekleyen cihaz var")]
    UntrustedDevice,
    #[error("grupta artık geçerli olmayan cihaz var")]
    StaleDevice,
    #[error("cihaz rehberde yok")]
    UnknownDevice,
    #[error("mesajı bu cihaz yazmış")]
    OwnMessage,
    #[error("mesaj biçimi geçersiz")]
    InvalidMessage,
    #[error("mesaj çözülemedi")]
    DecryptionFailed,
    #[error("mesajın içindeki bilgiler sunucunun bildirdiğiyle uyuşmuyor")]
    ContextMismatch,
    #[error("anahtar paketi geçersiz")]
    InvalidPackage,
    #[error("üyelik değişikliği kurallara uymuyor")]
    Rejected,
    #[error("davet bu cihaz için değil")]
    NotForThisDevice,
    #[error("saklanan durum okunamadı")]
    InvalidState,
    #[error("saklama anahtarı 32 bayt olmalı")]
    InvalidKey,
    #[error("grup işlemi yapılamadı")]
    Failed,
}

/// Sunucuya yüklenecek anahtar paketi (base64).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct KeyPackageUpload {
    pub id: String,
    pub content: String,
    pub last_resort: bool,
}

/// Bir cihazı gruba eklemek için sunucudan alınan paket.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ClaimedPackage {
    pub user_id: String,
    pub curve25519: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, uniffi::Record)]
pub struct GroupDevice {
    pub user_id: String,
    pub curve25519: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LeafStatus {
    Trusted,
    /// Rehberde var, kullanıcı henüz onaylamadı.
    Waiting,
    /// Rehberden silinmiş.
    Gone,
    /// Rehberde hiç görülmedi ya da imza anahtarı tutmuyor.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupLeaf {
    pub user_id: String,
    pub curve25519: String,
    pub status: LeafStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupEpochInfo {
    pub generation: u32,
    pub epoch: u64,
}

/// Sunucuya sunulacak üyelik değişikliği. `epoch` üstüne kurulduğu dönemdir.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct OutgoingCommit {
    pub id: String,
    pub conversation_id: String,
    pub generation: u32,
    pub epoch: u64,
    pub commit: String,
    pub welcome: Option<String>,
    pub added: Vec<GroupDevice>,
    pub removed: Vec<GroupDevice>,
    /// Bu değişiklikle gruba giren ve bilerek çıkarılan kişiler.
    pub users_added: Vec<String>,
    pub users_removed: Vec<String>,
}

/// Uygulanan değişikliğin kullanıcıya gösterilecek özeti; yapan kişi imzadan bilinir.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupChange {
    pub conversation_id: String,
    pub generation: u32,
    pub epoch: u64,
    pub by: GroupDevice,
    pub added: Vec<GroupDevice>,
    pub removed: Vec<GroupDevice>,
    /// Bu değişiklikle gruba ilk kez giren ve gruptan tümüyle çıkan kişiler.
    pub users_added: Vec<String>,
    pub users_removed: Vec<String>,
    /// Bu cihaz gruba bu değişiklikle katıldı; `added` o anki bütün cihazlardır.
    pub joined: bool,
    /// Var olan grup yeni kuşakla baştan kuruldu.
    pub reset: bool,
    pub removed_me: bool,
}

/// Yazmadan önce yapılması gereken bakım.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupPlan {
    pub add: Vec<GroupDevice>,
    pub remove: Vec<GroupDevice>,
    /// Gruptaki onay bekleyen cihazlar; varken yazılamaz.
    pub waiting: Vec<GroupDevice>,
    /// Bu cihazın anahtarı yenilenmeli.
    pub refresh: bool,
}

/// Diske yazılacak parça; `value` yoksa silinir.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct StatePart {
    pub name: String,
    pub value: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct StateChanges {
    pub revision: u64,
    pub parts: Vec<StatePart>,
}

#[derive(Serialize, Deserialize)]
struct Payload {
    t: ItemKind,
    f: String,
    c: String,
    i: String,
    d: String,
    ts: i64,
}

/// Commit'le birlikte imzalanan not: hangi kişi bilerek çıkarıldı. Cihazı giden ama
/// kendisi üye kalan kişiden böyle ayrılır.
#[derive(Default, Serialize, Deserialize)]
struct Note {
    #[serde(default)]
    left: BTreeSet<String>,
    /// Kurucunun seçtiği ama henüz cihazı eklenemeyen kişiler. Listeyi sunucu değil üyeler taşır.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    invited: Option<BTreeSet<String>>,
}

/// Baştan şifreli açılan ama anahtarı henüz kurulmamış grup; yarıda kesilen kurulum bundan sürer.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Draft {
    pub name: String,
    pub users: BTreeSet<String>,
    pub pomodoro: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct Package {
    id: String,
    content: String,
    last_resort: bool,
    published: bool,
    made_at: i64,
    #[serde(with = "entries_b64")]
    entries: Entries,
}

#[derive(Default, Serialize, Deserialize)]
struct Keys {
    packages: Vec<Package>,
    /// Şifreli olduğu görülen sohbetler ve en yüksek kuşakları. Hiç silinmez:
    /// sunucu sonradan "bu grup düz" diyemesin.
    pinned: BTreeMap<String, u32>,
    /// Bırakılan grubun son kuşağı ve dönemi. Eski davet yeniden oynatılırsa mesaj
    /// anahtarları baştan başlar ve yinelenirdi; bundan eskisi kabul edilmez.
    #[serde(default)]
    left: BTreeMap<String, (u32, u64)>,
    #[serde(default)]
    drafts: BTreeMap<String, Draft>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Head {
    conversation: String,
    generation: u32,
    /// Cihazı kalmasa da grubun üyesi sayılan kişiler.
    users: BTreeSet<String>,
    refreshed_at: i64,
    pending: Option<Pending>,
    /// Bu cihaz yeniden eklenmeyi istedi; aynı kuşaktan davet kabul edilir.
    rejoining: bool,
    signers: Vec<LeafKey>,
    /// `Note::invited`; bilinmiyorsa boş. Bir kez öğrenilince yalnızca kısalır.
    #[serde(default)]
    invited: Option<BTreeSet<String>>,
    /// Davetle girenler kuruluş commit'ini görmez; bekleyenler listesi ikinci commit'le duyurulur.
    #[serde(default)]
    announce: bool,
}

/// Yaprağın imza anahtarı ve geçerli olduğu dönemler. Kitaplık eski dönemin anahtarını
/// göstermez; geç gelen mesajın yazarı bununla rehbere bağlanır.
#[derive(Clone, Serialize, Deserialize)]
struct LeafKey {
    device: GroupDevice,
    ed25519: String,
    from: u64,
    until: Option<u64>,
}

impl Head {
    /// Sunucuda üye görünürse cihazları eklenebilecek kişiler.
    fn welcome_users(&self) -> BTreeSet<&String> {
        self.users.iter().chain(self.invited.iter().flatten()).collect()
    }

    fn track(&mut self, leaves: Vec<Leaf>, epoch: u64) {
        for s in self.signers.iter_mut().filter(|s| s.until.is_none()) {
            if !leaves.iter().any(|l| l.device == s.device && l.ed25519 == s.ed25519) {
                s.until = Some(epoch.saturating_sub(1));
            }
        }
        for Leaf { device, ed25519, .. } in leaves {
            let known = |s: &LeafKey| s.until.is_none() && s.device == device;
            if !self.signers.iter().any(known) {
                self.signers.push(LeafKey { device, ed25519, from: epoch, until: None });
            }
        }
        let oldest = epoch.saturating_sub(PAST_EPOCHS as u64);
        self.signers.retain(|s| s.until.is_none_or(|u| u >= oldest));
    }

    fn signer(&self, device: &GroupDevice, epoch: u64) -> Option<String> {
        self.signers
            .iter()
            .find(|s| s.device == *device && s.from <= epoch && s.until.is_none_or(|u| epoch <= u))
            .map(|s| s.ed25519.clone())
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    out: OutgoingCommit,
    users: BTreeSet<String>,
    #[serde(default)]
    invited: Option<BTreeSet<String>>,
}

#[derive(Clone)]
struct Group {
    head: Head,
    entries: Entries,
}

#[derive(Default)]
struct Inner {
    keys: Keys,
    groups: BTreeMap<String, Group>,
    /// Sunucu henüz kabul etmedi; kabul edilince `groups` içindekinin yerine geçer.
    creating: BTreeMap<String, Group>,
    revision: u64,
    dirty: BTreeMap<String, u64>,
    /// Son daveti gönderen, rehberde bulunamadıysa; akış onu sunucudan sorup aynı doğrulamayı yineler.
    unknown_inviter: Option<String>,
}

#[derive(uniffi::Object)]
pub struct GroupMachine {
    identity: Arc<CryptoMachine>,
    inner: Mutex<Inner>,
}

struct Provider {
    crypto: RustCrypto,
    storage: MemoryStorage,
}

impl OpenMlsProvider for Provider {
    type CryptoProvider = RustCrypto;
    type RandProvider = RustCrypto;
    type StorageProvider = MemoryStorage;

    fn storage(&self) -> &MemoryStorage {
        &self.storage
    }
    fn crypto(&self) -> &RustCrypto {
        &self.crypto
    }
    fn rand(&self) -> &RustCrypto {
        &self.crypto
    }
}

impl Provider {
    fn new(entries: Entries) -> Self {
        let values = RwLock::new(entries.into_iter().collect::<HashMap<_, _>>());
        Self { crypto: RustCrypto::default(), storage: MemoryStorage { values } }
    }

    fn into_entries(self) -> Entries {
        self.storage.values.into_inner().unwrap_or_else(|e| e.into_inner()).into_iter().collect()
    }
}

/// Yaprak, cihazın var olan Ed25519 kimliğiyle imzalar; güvenlik kodu grubu da kapsar.
struct DeviceSigner<'a>(&'a Identity);

impl Signer for DeviceSigner<'_> {
    fn sign(&self, payload: &[u8]) -> std::result::Result<Vec<u8>, SignerError> {
        Ok(self.0.device.account.sign(payload).to_bytes().to_vec())
    }
    fn signature_scheme(&self) -> SignatureScheme {
        SignatureScheme::ED25519
    }
}

#[uniffi::export]
impl GroupMachine {
    #[uniffi::constructor]
    pub fn create(identity: Arc<CryptoMachine>) -> Arc<Self> {
        Arc::new(Self { identity, inner: Mutex::default() })
    }

    /// Diskteki bütün parçalardan geri yükler.
    #[uniffi::constructor]
    pub fn restore(
        identity: Arc<CryptoMachine>,
        parts: Vec<StatePart>,
        key: Vec<u8>,
    ) -> Result<Arc<Self>> {
        let cipher = cipher(&key)?;
        let mut inner = Inner::default();
        for StatePart { name, value } in parts {
            let Some(value) = value else { continue };
            let plain = unseal(&cipher, &name, &value)?;
            if name == KEYS_PART {
                inner.keys = serde_json::from_slice(&plain).map_err(|_| GroupError::InvalidState)?;
            } else {
                let group = Group::decode(&plain)?;
                let target = if name == part_name(true, &group.head.conversation) {
                    &mut inner.creating
                } else if name == part_name(false, &group.head.conversation) {
                    &mut inner.groups
                } else {
                    return Err(GroupError::InvalidState);
                };
                target.insert(group.head.conversation.clone(), group);
            }
        }
        Ok(Arc::new(Self { identity, inner: Mutex::new(inner) }))
    }

    /// Son yazmadan beri değişen parçalar, şifreli. Hepsi tek işlemde diske yazılmalı ve
    /// ağa bir şey çıkmadan önce yazılmış olmalı: yoksa çökmeden sonra anahtar yinelenir.
    pub fn changes(&self, key: Vec<u8>) -> Result<StateChanges> {
        let cipher = cipher(&key)?;
        let inner = self.lock();
        let mut parts = Vec::new();
        for name in inner.dirty.keys() {
            let plain = if name == KEYS_PART {
                Some(serde_json::to_vec(&inner.keys).map_err(|_| GroupError::Failed)?)
            } else if let Some(id) = name.strip_prefix("new:") {
                inner.creating.get(id).map(Group::encode).transpose()?
            } else {
                let id = name.strip_prefix("group:").unwrap_or_default();
                inner.groups.get(id).map(Group::encode).transpose()?
            };
            let value = plain.map(|p| seal(&cipher, name, &p)).transpose()?;
            parts.push(StatePart { name: name.clone(), value });
        }
        Ok(StateChanges { revision: inner.revision, parts })
    }

    /// `changes` çıktısı diske yazıldı.
    pub fn changes_saved(&self, revision: u64) {
        self.lock().dirty.retain(|_, r| *r > revision);
    }

    // --- Anahtar paketleri ---

    /// Tek kullanımlık paket üretir. Diske yazıldıktan sonra yüklenmeli.
    pub fn generate_key_packages(&self, count: u32) -> Result<()> {
        let mut inner = self.lock();
        let identity = self.identity.lock();
        for _ in 0..count.min(100) {
            let package = new_package(&identity, false)?;
            inner.keys.packages.push(package);
        }
        inner.touch_keys();
        Ok(())
    }

    /// Yedek paket yoksa ya da eskidiyse yenisini üretir, ömrü dolanları siler. `on_server`
    /// yanlışsa sunucuda yedek kalmamıştır (cihaz yeniden kaydolmuş olabilir).
    pub fn rotate_key_packages(&self, on_server: bool) -> Result<()> {
        let now = now();
        let mut inner = self.lock();
        let before = inner.keys.packages.len();
        inner.keys.packages.retain(|p| now - p.made_at < PACKAGE_AGE);
        let usable = |p: &&Package| p.last_resort && (on_server || !p.published);
        let newest = inner.keys.packages.iter().filter(usable).map(|p| p.made_at).max();
        if newest.is_none_or(|at| now - at > LAST_RESORT_AGE) {
            let package = new_package(&self.identity.lock(), true)?;
            // Bir önceki, yoldaki davetler için kalır.
            let old: Vec<_> =
                inner.keys.packages.iter().filter(|p| p.last_resort).map(|p| p.id.clone()).collect();
            if old.len() > 1 {
                inner.keys.packages.retain(|p| p.id != old[0]);
            }
            inner.keys.packages.push(package);
            inner.touch_keys();
        } else if inner.keys.packages.len() != before {
            inner.touch_keys();
        }
        Ok(())
    }

    pub fn unpublished_key_packages(&self) -> Vec<KeyPackageUpload> {
        let inner = self.lock();
        inner
            .keys
            .packages
            .iter()
            .filter(|p| !p.published)
            .map(|p| KeyPackageUpload {
                id: p.id.clone(),
                content: p.content.clone(),
                last_resort: p.last_resort,
            })
            .collect()
    }

    pub fn mark_key_packages_published(&self, ids: Vec<String>) {
        let mut inner = self.lock();
        for p in inner.keys.packages.iter_mut().filter(|p| ids.contains(&p.id)) {
            p.published = true;
        }
        inner.touch_keys();
    }

    // --- Durum ---

    /// Sohbetin şifreli olduğu bir kez görüldü mü? Görüldüyse düz mesaj ne yazılır ne okunur.
    pub fn is_encrypted(&self, conversation_id: String) -> bool {
        let id = normalize(&conversation_id);
        let inner = self.lock();
        let keys = &inner.keys;
        keys.pinned.contains_key(&id) || keys.drafts.contains_key(&id) || inner.groups.contains_key(&id)
    }

    /// Sunucu sohbeti şifreli gösterdi; anahtar henüz gelmemiş olsa da sabitlenir.
    pub fn pin_encrypted(&self, conversation_id: String) {
        self.lock().pin(&normalize(&conversation_id), 0);
    }

    pub fn epoch(&self, conversation_id: String) -> Option<GroupEpochInfo> {
        let inner = self.lock();
        let group = inner.groups.get(&normalize(&conversation_id))?;
        let (_, mls) = group.load().ok()?;
        Some(GroupEpochInfo { generation: group.head.generation, epoch: mls.epoch().as_u64() })
    }

    /// Anahtarı bu cihazda olan gruplar.
    pub fn conversations(&self) -> Vec<String> {
        self.lock().groups.keys().cloned().collect()
    }

    /// MLS ağacındaki cihazlar: grubu gerçekten okuyabilenlerin listesi.
    pub fn members(&self, conversation_id: String) -> Result<Vec<GroupLeaf>> {
        let inner = self.lock();
        let (_, mls) = inner.group(&conversation_id)?.load()?;
        let identity = self.identity.lock();
        let mut out: Vec<_> = leaves(&mls)?
            .into_iter()
            .map(|l| GroupLeaf {
                status: status(&identity, &l),
                user_id: l.device.user_id,
                curve25519: l.device.curve25519,
            })
            .collect();
        out.sort_by(|a, b| (&a.user_id, &a.curve25519).cmp(&(&b.user_id, &b.curve25519)));
        Ok(out)
    }

    /// Bu kişiyle bu sohbette arama bağlantısı kurulabilir mi? Şifreli grupta aramadakileri sunucu
    /// söyler, üyeliği ise doğrulanmış ağaç; düz sohbette bakılacak ağaç yoktur.
    pub fn may_call(&self, conversation_id: String, user_id: String) -> bool {
        if !self.is_encrypted(conversation_id.clone()) {
            return true;
        }
        let user = normalize(&user_id);
        self.members(conversation_id).is_ok_and(|all| all.iter().any(|l| l.user_id == user))
    }

    /// Yazmadan önce gereken bakım. Rehber önce tazelenmiş olmalı. `member_users` sunucunun
    /// üye listesidir; grubun kendisinin tanımadığı kimse buradan eklenmez.
    /// `rejoining` yeniden eklenmek isteyen cihazların Curve25519 anahtarlarıdır.
    pub fn plan(
        &self,
        conversation_id: String,
        member_users: Vec<String>,
        rejoining: Vec<String>,
    ) -> Result<GroupPlan> {
        let inner = self.lock();
        let group = inner.group(&conversation_id)?;
        let (_, mls) = group.load()?;
        let identity = self.identity.lock();
        let me = own_device(&identity);
        let members: BTreeSet<_> = member_users.iter().map(|u| normalize(u)).collect();

        let mut plan = GroupPlan {
            add: Vec::new(),
            remove: Vec::new(),
            waiting: Vec::new(),
            // Beklenen kişi kendisi ayrıldıysa liste imzalı olarak kısalmalı, sunucu onu geri getiremesin.
            refresh: now() - group.head.refreshed_at > REFRESH_AFTER
                || group.head.announce
                || group.head.invited.iter().flatten().any(|u| !members.contains(u)),
        };
        let mut present = BTreeSet::new();
        for leaf in leaves(&mls)? {
            let device = leaf.device.clone();
            if device == me {
                continue;
            }
            let swap = rejoining.contains(&device.curve25519);
            match status(&identity, &leaf) {
                _ if !members.contains(&device.user_id) => plan.remove.push(device.clone()),
                LeafStatus::Gone | LeafStatus::Unknown => plan.remove.push(device.clone()),
                _ if swap => plan.remove.push(device.clone()),
                LeafStatus::Waiting => plan.waiting.push(device.clone()),
                LeafStatus::Trusted => {}
            }
            if !swap {
                present.insert(device);
            }
        }
        for user in group.head.welcome_users().into_iter().filter(|u| members.contains(*u)) {
            for known in identity.peers.get(user).into_iter().flatten() {
                let device =
                    GroupDevice { user_id: user.clone(), curve25519: known.curve25519.clone() };
                if known.active && known.trusted && device != me && !present.contains(&device) {
                    plan.add.push(device);
                }
            }
        }
        Ok(plan)
    }

    // --- Üyelik değişikliği ---

    /// Grubu bu cihazla kurar. Var olan grup için `generation` öncekinden büyük olmalı;
    /// eski anahtarlar sunucu kabul edene kadar durur.
    pub fn prepare_create(
        &self,
        commit_id: String,
        conversation_id: String,
        generation: u32,
        packages: Vec<ClaimedPackage>,
    ) -> Result<OutgoingCommit> {
        self.prepare_group(commit_id, &conversation_id, generation, packages, None)
    }

    /// Cihaz ekleyen, çıkaran ya da (ikisi de boşsa) yalnızca bu cihazın anahtarını yenileyen
    /// commit. `left_users` gruptan tümüyle çıkan kişilerdir.
    pub fn prepare_change(
        &self,
        commit_id: String,
        conversation_id: String,
        add: Vec<ClaimedPackage>,
        remove: Vec<GroupDevice>,
        left_users: Vec<String>,
    ) -> Result<OutgoingCommit> {
        let id = normalize(&conversation_id);
        let mut inner = self.lock();
        let mut group = inner.group(&id)?.clone();
        // 0.10.0 bekleyen commit'i sessizce ezer; önce sonucu öğrenilmeli.
        if group.head.pending.is_some() {
            return Err(GroupError::CommitPending);
        }
        let identity = self.identity.lock();
        let (provider, mls) = group.load()?;
        let left: Vec<_> = left_users.iter().map(|u| normalize(u)).collect();
        let out =
            build_commit(&mut group, &identity, provider, mls, commit_id, add, &remove, &left)?;
        inner.groups.insert(id.clone(), group);
        inner.touch(false, &id);
        Ok(out)
    }

    /// Sonucu belli olmayan commit; çökmeden sonra aynı kimlikle yeniden gönderilir.
    pub fn pending_commit(&self, conversation_id: String) -> Option<OutgoingCommit> {
        let id = normalize(&conversation_id);
        let inner = self.lock();
        let mut groups = inner.creating.get(&id).into_iter().chain(inner.groups.get(&id));
        groups.find_map(|g| g.head.pending.as_ref().map(|p| p.out.clone()))
    }

    pub fn pending_conversations(&self) -> Vec<String> {
        let inner = self.lock();
        let ids: BTreeSet<_> = inner
            .creating
            .iter()
            .chain(&inner.groups)
            .filter(|(_, g)| g.head.pending.is_some())
            .map(|(id, _)| id.clone())
            .collect();
        ids.into_iter().collect()
    }

    /// Sunucu commit'i kabul etti; ancak şimdi uygulanır.
    pub fn commit_accepted(&self, conversation_id: String, commit_id: String) -> Result<GroupChange> {
        let id = normalize(&conversation_id);
        let mut inner = self.lock();
        let creating = inner.creating.get(&id).is_some_and(|g| g.pending_id() == Some(&commit_id));
        let source = if creating { inner.creating.get(&id) } else { inner.groups.get(&id) };
        let mut group = source.cloned().ok_or(GroupError::NoGroup)?;
        if group.pending_id() != Some(&commit_id) {
            return Err(GroupError::NoGroup);
        }
        let change = merge_pending(&mut group, &self.identity.lock(), inner.groups.contains_key(&id))?;
        let generation = group.head.generation;
        inner.groups.insert(id.clone(), group);
        if creating {
            inner.creating.remove(&id);
            inner.touch(true, &id);
        }
        inner.pin(&id, generation);
        inner.touch(false, &id);
        Ok(change)
    }

    /// Dönemi başkası kazandı ya da sunucu reddetti; commit bırakılır.
    pub fn commit_rejected(&self, conversation_id: String) -> Result<()> {
        let id = normalize(&conversation_id);
        let mut inner = self.lock();
        if inner.creating.remove(&id).is_some() {
            inner.touch(true, &id);
            return Ok(());
        }
        let mut group = inner.group(&id)?.clone();
        group.clear_pending()?;
        inner.groups.insert(id.clone(), group);
        inner.touch(false, &id);
        Ok(())
    }

    /// Sunucudan sırayla gelen commit'i uygular. Daha önce uygulanmışsa `None` döner.
    pub fn apply_commit(
        &self,
        conversation_id: String,
        generation: u32,
        epoch: u64,
        commit: String,
    ) -> Result<Option<GroupChange>> {
        let id = normalize(&conversation_id);
        let mut inner = self.lock();
        let mut group = inner.group(&id)?.clone();
        if generation != group.head.generation {
            return if generation < group.head.generation {
                Ok(None)
            } else {
                Err(GroupError::MissedCommits)
            };
        }
        let (_, mls) = group.load()?;
        let local = mls.epoch().as_u64();
        if epoch != local {
            return if epoch < local { Ok(None) } else { Err(GroupError::MissedCommits) };
        }
        let identity = self.identity.lock();
        // Yanıtı alınamadan çökülen kendi commit'imiz: sunucu kabul etmiş.
        let change = if group.head.pending.as_ref().is_some_and(|p| p.out.commit == commit) {
            merge_pending(&mut group, &identity, true)?
        } else {
            group.clear_pending()?;
            receive_commit(&mut group, &identity, &commit)?
        };
        drop(identity);
        if change.removed_me {
            inner.drop_group(&id);
        } else {
            inner.groups.insert(id.clone(), group);
        }
        inner.touch(false, &id);
        Ok(Some(change))
    }

    /// Daveti işler. `UntrustedDevice` ve `UnknownDevice` dönerse davet tüketilmemiştir:
    /// rehber tazelenip ya da cihaz onaylanıp yeniden denenebilir.
    pub fn join(&self, conversation_id: String, generation: u32, welcome: String) -> Result<GroupChange> {
        let id = normalize(&conversation_id);
        let mut inner = self.lock();
        let current = inner.groups.get(&id).cloned();
        let pinned = inner.keys.pinned.get(&id).copied().unwrap_or(0);
        if generation == 0 || generation < pinned {
            return Err(GroupError::Rejected);
        }
        if let Some(group) = &current {
            if generation == group.head.generation && !group.head.rejoining {
                return Err(GroupError::AlreadyMember);
            }
        }

        let MlsMessageBodyIn::Welcome(welcome) = parse(&welcome)?.extract() else {
            return Err(GroupError::InvalidMessage);
        };
        if welcome.ciphersuite() != SUITE {
            return Err(GroupError::Rejected);
        }
        let refs: Vec<_> =
            welcome.secrets().iter().map(|s| base64_encode(s.new_member().as_slice())).collect();
        let package = inner
            .keys
            .packages
            .iter()
            .find(|p| refs.contains(&p.id))
            .cloned()
            .ok_or(GroupError::NotForThisDevice)?;

        let mut floor = inner.keys.left.get(&id).copied().unwrap_or_default();
        if let Some(group) = &current {
            floor = floor.max((group.head.generation, group.load()?.1.epoch().as_u64()));
        }
        let identity = self.identity.lock();
        let provider = Provider::new(package.entries.clone());
        let staged = StagedWelcome::build_from_welcome(&provider, &join_config(), welcome)
            .map_err(|_| GroupError::Rejected)?
            .skip_lifetime_validation()
            .build()
            .map_err(|_| GroupError::Rejected)?;
        if *staged.group_context().group_id() != group_id(&id, generation)
            || staged.group_context().extensions().iter().next().is_some()
        {
            return Err(GroupError::ContextMismatch);
        }
        if (generation, staged.group_context().epoch().as_u64()) <= floor {
            return Err(GroupError::Rejected);
        }
        let sender = staged.welcome_sender().map_err(|_| GroupError::Rejected)?;
        let sender = parse_leaf(sender.credential(), sender.signature_key().as_slice())?;
        match status(&identity, &sender) {
            LeafStatus::Trusted => {}
            LeafStatus::Waiting => return Err(GroupError::UntrustedDevice),
            LeafStatus::Gone | LeafStatus::Unknown => {
                inner.unknown_inviter = Some(sender.device.user_id);
                return Err(GroupError::UnknownDevice);
            }
        }
        // Var olan grubu ancak o grubun bir üyesi baştan kurabilir.
        if current.as_ref().is_some_and(|g| !g.head.users.contains(&sender.device.user_id)) {
            return Err(GroupError::Rejected);
        }

        let mls = staged.into_group(&provider).map_err(|_| GroupError::Rejected)?;
        let all = unique_leaves(&mls)?;
        let users: BTreeSet<_> = all.iter().map(|l| l.device.user_id.clone()).collect();
        let before = current.as_ref().map(|g| g.head.users.clone()).unwrap_or_default();
        let me = own_device(&identity);
        let change = GroupChange {
            conversation_id: id.clone(),
            generation,
            epoch: mls.epoch().as_u64(),
            by: sender.device,
            added: all.iter().map(|l| l.device.clone()).filter(|d| *d != me).collect(),
            removed: Vec::new(),
            users_added: users.difference(&before).cloned().collect(),
            users_removed: before.difference(&users).cloned().collect(),
            joined: true,
            reset: pinned > 0 && generation > pinned,
            removed_me: false,
        };
        drop(identity);

        let mut group = Group {
            head: Head {
                conversation: id.clone(),
                generation,
                users,
                // Yedek paketin anahtarı başka davetlerde de geçebilir; hemen yenilensin.
                refreshed_at: if package.last_resort { 0 } else { now() },
                pending: None,
                rejoining: false,
                signers: Vec::new(),
                invited: current.filter(|g| g.head.generation == generation).and_then(|g| g.head.invited),
                announce: false,
            },
            entries: Entries::new(),
        };
        group.head.track(all, mls.epoch().as_u64());
        group.store(provider, &mls)?;
        if !package.last_resort {
            inner.keys.packages.retain(|p| p.id != package.id);
        }
        // Aynı anda biz de kuruyorduk ve sunucu başkasını seçti.
        if inner.creating.get(&id).is_some_and(|g| g.head.generation <= generation) {
            inner.creating.remove(&id);
            inner.touch(true, &id);
        }
        inner.groups.insert(id.clone(), group);
        inner.pin(&id, generation);
        inner.touch_keys();
        inner.touch(false, &id);
        Ok(change)
    }

    /// Bu cihaz grubu sürdüremiyor ve yeniden eklenmek istedi.
    pub fn mark_rejoining(&self, conversation_id: String) {
        let id = normalize(&conversation_id);
        let mut inner = self.lock();
        if let Some(group) = inner.groups.get_mut(&id) {
            group.head.rejoining = true;
            inner.touch(false, &id);
        }
    }

    pub fn is_rejoining(&self, conversation_id: String) -> bool {
        self.lock().groups.get(&normalize(&conversation_id)).is_some_and(|g| g.head.rejoining)
    }

    /// Sohbet kapandı ya da kullanıcı ayrıldı; anahtarlar silinir, şifreli olduğu unutulmaz.
    pub fn forget(&self, conversation_id: String) {
        let id = normalize(&conversation_id);
        let mut inner = self.lock();
        inner.drop_group(&id);
        if inner.creating.remove(&id).is_some() {
            inner.touch(true, &id);
        }
    }

    // --- Mesaj ---

    /// Mesajı grubun bugünkü dönemiyle şifreler. Durum diske yazılmadan gönderilmemeli.
    pub fn seal(&self, item: Item) -> Result<String> {
        if !matches!(item.kind, ItemKind::Message | ItemKind::Edit) {
            return Err(GroupError::InvalidMessage);
        }
        let id = normalize(&item.conversation_id);
        let mut inner = self.lock();
        let mut group = inner.group(&id)?.clone();
        if group.head.rejoining {
            return Err(GroupError::NoGroup);
        }
        if group.head.pending.is_some() {
            return Err(GroupError::CommitPending);
        }
        let (provider, mut mls) = group.load()?;
        let identity = self.identity.lock();
        let mut waiting = false;
        for leaf in leaves(&mls)? {
            match status(&identity, &leaf) {
                LeafStatus::Trusted => {}
                LeafStatus::Waiting => waiting = true,
                LeafStatus::Gone | LeafStatus::Unknown => return Err(GroupError::StaleDevice),
            }
        }
        if waiting {
            return Err(GroupError::UntrustedDevice);
        }
        let payload = Payload {
            t: item.kind,
            f: identity.user_id.clone(),
            c: id.clone(),
            i: normalize(&item.id),
            d: item.body,
            ts: item.sent_at_ms,
        };
        let payload = serde_json::to_vec(&payload).map_err(|_| GroupError::Failed)?;
        let epoch = mls.epoch().as_u64();
        let message = mls
            .create_message(&provider, &DeviceSigner(&identity), &payload)
            .map_err(|_| GroupError::Failed)?;
        let body = base64_encode(message.to_bytes().map_err(|_| GroupError::Failed)?);
        drop(identity);
        let generation = group.head.generation;
        group.store(provider, &mls)?;
        inner.groups.insert(id.clone(), group);
        inner.touch(false, &id);
        Ok(format!("{WIRE_PREFIX}{generation}:{epoch}:{body}"))
    }

    /// Gelen mesajı çözer. Hata dönerse hiçbir anahtar tüketilmemiştir; `MissedCommits`
    /// ve `UntrustedDevice` giderilince aynı mesaj yeniden denenebilir.
    pub fn open(
        &self,
        sender_user_id: String,
        conversation_id: String,
        message_id: String,
        content: String,
    ) -> Result<OpenedItem> {
        let id = normalize(&conversation_id);
        let header = group_header(&content).ok_or(GroupError::InvalidMessage)?;
        let mut inner = self.lock();
        let mut group = inner.group(&id)?.clone();
        let (provider, mut mls) = group.load()?;
        let local = (group.head.generation, mls.epoch().as_u64());
        if (header.generation, header.epoch) > local {
            return Err(GroupError::MissedCommits);
        }
        if header.generation < local.0 {
            return Err(GroupError::BeforeJoin);
        }

        let body = content.rsplit(':').next().unwrap_or_default();
        let message = private_message(body, &group, header.epoch)?;
        let first = group.head.signers.iter().map(|s| s.from).min().unwrap_or(0);
        let processed = mls.process_message(&provider, message).map_err(|_| {
            if header.epoch < first { GroupError::BeforeJoin } else { GroupError::DecryptionFailed }
        })?;
        let credential = processed.credential().clone();
        let plain = match processed.into_content() {
            ProcessedMessageContent::ApplicationMessage(plain) => plain,
            ProcessedMessageContent::OwnPrivateMessage => return Err(GroupError::OwnMessage),
            _ => return Err(GroupError::Rejected),
        };
        let sender = parse_credential(&credential)?;
        let signer = group.head.signer(&sender, header.epoch).ok_or(GroupError::UnknownDevice)?;

        let identity = self.identity.lock();
        let known = identity
            .peers
            .get(&sender.user_id)
            .and_then(|list| list.iter().find(|k| k.curve25519 == sender.curve25519))
            // Bir üye, başkasının adını taşıyan ama kendi imzaladığı bir yaprak ekleyebilir.
            .filter(|k| k.ed25519 == signer)
            .ok_or(GroupError::UnknownDevice)?;
        if !known.trusted {
            return Err(GroupError::UntrustedDevice);
        }
        drop(identity);

        let payload: Payload =
            serde_json::from_slice(&plain.into_bytes()).map_err(|_| GroupError::InvalidMessage)?;
        if sender.user_id != normalize(&sender_user_id)
            || payload.f != sender.user_id
            || payload.c != id
            || payload.i != normalize(&message_id)
            || !matches!(payload.t, ItemKind::Message | ItemKind::Edit)
        {
            return Err(GroupError::ContextMismatch);
        }
        group.store(provider, &mls)?;
        inner.groups.insert(id.clone(), group);
        inner.touch(false, &id);
        Ok(OpenedItem {
            kind: payload.t,
            conversation_id: payload.c,
            id: payload.i,
            body: payload.d,
            sent_at_ms: payload.ts,
            sender_device: sender.curve25519,
        })
    }
}

/// Şifreli grup mesajının açıktaki başlığı; sunucu da aynısını okur.
#[uniffi::export]
pub fn group_header(content: &str) -> Option<GroupEpochInfo> {
    let mut parts = content.strip_prefix(WIRE_PREFIX)?.splitn(3, ':');
    let generation = parts.next()?.parse().ok()?;
    let epoch = parts.next()?.parse().ok()?;
    parts.next().filter(|b| !b.is_empty())?;
    Some(GroupEpochInfo { generation, epoch })
}

impl GroupMachine {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        // Durum yalnızca işlem bitince yerine konur; zehirli kilitte de tutarlıdır.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `prepare_create`; `invited` cihazı henüz eklenemeyen ama kurucunun seçtiği kişilerdir.
    pub(crate) fn prepare_group(
        &self,
        commit_id: String,
        conversation_id: &str,
        generation: u32,
        packages: Vec<ClaimedPackage>,
        invited: Option<BTreeSet<String>>,
    ) -> Result<OutgoingCommit> {
        let id = normalize(conversation_id);
        if id.is_empty() || id.contains(':') || generation == 0 {
            return Err(GroupError::Rejected);
        }
        let mut inner = self.lock();
        if inner.creating.contains_key(&id) {
            return Err(GroupError::CommitPending);
        }
        if inner.keys.pinned.get(&id).is_some_and(|g| *g >= generation) {
            return Err(GroupError::AlreadyMember);
        }
        let identity = self.identity.lock();
        let provider = Provider::new(Entries::new());
        let signer = DeviceSigner(&identity);
        let mls = MlsGroup::builder()
            .with_group_id(group_id(&id, generation))
            .ciphersuite(SUITE)
            .with_capabilities(capabilities())
            .with_wire_format_policy(PURE_CIPHERTEXT_WIRE_FORMAT_POLICY)
            .padding_size(PADDING)
            .max_past_epochs(PAST_EPOCHS)
            .use_ratchet_tree_extension(true)
            .sender_ratchet_configuration(ratchet_config())
            .build(&provider, &signer, credential(&identity))
            .map_err(|_| GroupError::Failed)?;
        let mut group = Group {
            head: Head {
                conversation: id.clone(),
                generation,
                users: BTreeSet::from([identity.user_id.clone()]),
                refreshed_at: now(),
                pending: None,
                rejoining: false,
                signers: Vec::new(),
                announce: invited.as_ref().is_some_and(|i| !i.is_empty()),
                invited,
            },
            entries: Entries::new(),
        };
        let out =
            build_commit(&mut group, &identity, provider, mls, commit_id, packages, &[], &[])?;
        inner.creating.insert(id.clone(), group);
        inner.touch(true, &id);
        Ok(out)
    }

    pub(crate) fn take_unknown_inviter(&self) -> Option<String> {
        self.lock().unknown_inviter.take()
    }

    pub(crate) fn invited(&self, conversation: &str) -> BTreeSet<String> {
        let inner = self.lock();
        inner.group(conversation).ok().and_then(|g| g.head.invited.clone()).unwrap_or_default()
    }

    /// Bekleyenler listesi henüz duyurulmadı.
    pub(crate) fn unannounced(&self, conversation: &str) -> bool {
        self.lock().group(conversation).is_ok_and(|g| g.head.announce)
    }

    /// Bozuk paket yalnızca kendi sahibini dışarıda bıraksın diye önceden ayıklanır.
    pub(crate) fn usable(&self, packages: Vec<ClaimedPackage>) -> Vec<ClaimedPackage> {
        let identity = self.identity.lock();
        let provider = Provider::new(Entries::new());
        let good = |p: &ClaimedPackage| {
            let device = GroupDevice { user_id: normalize(&p.user_id), curve25519: p.curve25519.clone() };
            check_package(&identity, &provider, &device, &p.content).is_ok()
        };
        packages.into_iter().filter(good).collect()
    }

    pub(crate) fn drafts(&self) -> BTreeMap<String, Draft> {
        self.lock().keys.drafts.clone()
    }

    pub(crate) fn set_draft(&self, conversation: &str, draft: Option<Draft>) {
        let id = normalize(conversation);
        let mut inner = self.lock();
        let changed = match draft {
            Some(draft) => inner.keys.drafts.insert(id, draft).is_none(),
            None => inner.keys.drafts.remove(&id).is_some(),
        };
        if changed {
            inner.touch_keys();
        }
    }
}

impl Inner {
    fn group(&self, conversation: &str) -> Result<&Group> {
        self.groups.get(&normalize(conversation)).ok_or(GroupError::NoGroup)
    }

    fn mark(&mut self, name: String) {
        self.revision += 1;
        self.dirty.insert(name, self.revision);
    }

    fn touch(&mut self, creating: bool, id: &str) {
        self.mark(part_name(creating, id));
    }

    fn touch_keys(&mut self) {
        self.mark(KEYS_PART.to_owned());
    }

    fn drop_group(&mut self, id: &str) {
        let Some(group) = self.groups.remove(id) else { return };
        let epoch = group.load().map_or(u64::MAX, |(_, mls)| mls.epoch().as_u64());
        self.keys.left.insert(id.to_owned(), (group.head.generation, epoch));
        self.touch_keys();
        self.touch(false, id);
    }

    fn pin(&mut self, id: &str, generation: u32) {
        let old = self.keys.pinned.get(id).copied();
        if old.is_none_or(|g| g < generation) {
            self.keys.pinned.insert(id.to_owned(), generation);
            self.touch_keys();
        }
    }
}

impl Group {
    fn load(&self) -> Result<(Provider, MlsGroup)> {
        let provider = Provider::new(self.entries.clone());
        let id = group_id(&self.head.conversation, self.head.generation);
        let mls = MlsGroup::load(provider.storage(), &id)
            .map_err(|_| GroupError::InvalidState)?
            .ok_or(GroupError::InvalidState)?;
        Ok((provider, mls))
    }

    /// Kitaplığın geride bıraktığı eski dönem anahtarlarını atıp durumu yerine koyar.
    fn store(&mut self, provider: Provider, mls: &MlsGroup) -> Result<()> {
        let mut current = b"EpochKeyPairs".to_vec();
        for part in [
            serde_json::to_vec(mls.group_id()),
            serde_json::to_vec(&mls.epoch()),
            serde_json::to_vec(&mls.own_leaf_index().u32()),
        ] {
            current.extend(part.map_err(|_| GroupError::Failed)?);
        }
        let mut entries = provider.into_entries();
        if !entries.keys().any(|k| k.starts_with(&current)) {
            return Err(GroupError::Failed);
        }
        entries.retain(|k, _| {
            !(k.starts_with(b"KeyPackage")
                || k.starts_with(b"EncryptionKeyPair")
                || k.starts_with(b"EpochKeyPairs") && !k.starts_with(&current))
        });
        self.entries = entries;
        Ok(())
    }

    fn pending_id(&self) -> Option<&String> {
        self.head.pending.as_ref().map(|p| &p.out.id)
    }

    fn clear_pending(&mut self) -> Result<()> {
        if self.head.pending.take().is_some() {
            let (provider, mut mls) = self.load()?;
            mls.clear_pending_commit(provider.storage()).map_err(|_| GroupError::Failed)?;
            self.store(provider, &mls)?;
        }
        Ok(())
    }

    fn encode(&self) -> Result<Vec<u8>> {
        let head = serde_json::to_vec(&self.head).map_err(|_| GroupError::Failed)?;
        let mut out = Vec::new();
        let mut put = |bytes: &[u8]| {
            out.extend((bytes.len() as u32).to_be_bytes());
            out.extend(bytes);
        };
        put(&head);
        for (k, v) in &self.entries {
            put(k);
            put(v);
        }
        Ok(out)
    }

    fn decode(mut bytes: &[u8]) -> Result<Self> {
        let mut take = || -> Result<Option<Vec<u8>>> {
            if bytes.is_empty() {
                return Ok(None);
            }
            let (len, rest) = bytes.split_first_chunk::<4>().ok_or(GroupError::InvalidState)?;
            let (value, rest) = rest
                .split_at_checked(u32::from_be_bytes(*len) as usize)
                .ok_or(GroupError::InvalidState)?;
            bytes = rest;
            Ok(Some(value.to_vec()))
        };
        let head = take()?.ok_or(GroupError::InvalidState)?;
        let head = serde_json::from_slice(&head).map_err(|_| GroupError::InvalidState)?;
        let mut entries = Entries::new();
        while let Some(key) = take()? {
            entries.insert(key, take()?.ok_or(GroupError::InvalidState)?);
        }
        Ok(Self { head, entries })
    }
}

struct Leaf {
    device: GroupDevice,
    ed25519: String,
    index: LeafNodeIndex,
}

#[allow(clippy::too_many_arguments)]
fn build_commit(
    group: &mut Group,
    identity: &Identity,
    provider: Provider,
    mut mls: MlsGroup,
    commit_id: String,
    add: Vec<ClaimedPackage>,
    remove: &[GroupDevice],
    left: &[String],
) -> Result<OutgoingCommit> {
    let current = leaves(&mls)?;
    let me = own_device(identity);
    let mut removed = Vec::new();
    let mut indexes = Vec::new();
    for leaf in &current {
        if leaf.device != me && (remove.contains(&leaf.device) || left.contains(&leaf.device.user_id)) {
            removed.push(leaf.device.clone());
            indexes.push(leaf.index);
        }
    }
    let mut added = Vec::new();
    let mut packages = Vec::new();
    for claimed in add {
        let device = GroupDevice {
            user_id: normalize(&claimed.user_id),
            curve25519: claimed.curve25519.clone(),
        };
        let stays = current.iter().any(|l| l.device == device) && !removed.contains(&device);
        if stays || added.contains(&device) {
            return Err(GroupError::AlreadyMember);
        }
        packages.push(check_package(identity, &provider, &device, &claimed.content)?);
        added.push(device);
    }
    // Aynı commit'te hem çıkarılıp hem eklenen kişi ayrılmış sayılmaz.
    let comes = |u: &String| added.iter().any(|d| d.user_id == *u);
    let left: BTreeSet<_> = left.iter().filter(|u| !comes(u)).cloned().collect();
    let still = |u: &&String| !comes(u) && !left.contains(*u);
    let invited = group.head.invited.as_ref().map(|list| list.iter().filter(still).cloned().collect());
    let note = Note { left, invited };
    let mut users: BTreeSet<_> = group.head.users.difference(&note.left).cloned().collect();
    users.extend(added.iter().map(|d| d.user_id.clone()));

    let epoch = mls.epoch().as_u64();
    let bundle = mls
        .commit_builder()
        .consume_proposal_store(false)
        .force_self_update(true)
        .propose_removals(indexes)
        .propose_adds(packages)
        .leaf_node_lifetime_policy(LeafNodeLifetimePolicy::Skip)
        .with_aad(serde_json::to_vec(&note).map_err(|_| GroupError::Failed)?)
        .load_psks(provider.storage())
        .map_err(|_| GroupError::Failed)?
        .build(provider.rand(), provider.crypto(), &DeviceSigner(identity), |_| true)
        .map_err(|_| GroupError::Rejected)?
        .stage_commit(&provider)
        .map_err(|_| GroupError::Failed)?;
    let (commit, welcome, _) = bundle.into_messages();
    let encode = |m: MlsMessageOut| m.to_bytes().map(base64_encode).map_err(|_| GroupError::Failed);
    let out = OutgoingCommit {
        id: commit_id,
        conversation_id: group.head.conversation.clone(),
        generation: group.head.generation,
        epoch,
        commit: encode(commit)?,
        welcome: welcome.map(encode).transpose()?,
        added,
        removed,
        users_added: users.difference(&group.head.users).cloned().collect(),
        // Cihazı hiç eklenememiş kişi de çıkarılabilir.
        users_removed: note.left.iter().cloned().collect(),
    };
    group.store(provider, &mls)?;
    group.head.pending = Some(Pending { out: out.clone(), users, invited: note.invited });
    Ok(out)
}

fn merge_pending(group: &mut Group, identity: &Identity, existed: bool) -> Result<GroupChange> {
    let Pending { out, users, invited } = group.head.pending.take().ok_or(GroupError::NoGroup)?;
    let (provider, mut mls) = group.load()?;
    mls.merge_pending_commit(&provider).map_err(|_| GroupError::Failed)?;
    group.head.invited = invited;
    group.head.announce &= out.epoch == 0;
    let before = std::mem::replace(&mut group.head.users, users);
    let after = &group.head.users;
    let change = GroupChange {
        conversation_id: out.conversation_id,
        generation: out.generation,
        epoch: mls.epoch().as_u64(),
        by: own_device(identity),
        added: out.added,
        removed: out.removed,
        users_added: after.difference(&before).cloned().collect(),
        users_removed: out.users_removed,
        joined: false,
        reset: out.epoch == 0 && existed,
        removed_me: false,
    };
    group.head.refreshed_at = now();
    group.head.track(leaves(&mls)?, mls.epoch().as_u64());
    group.store(provider, &mls)?;
    Ok(change)
}

fn receive_commit(group: &mut Group, identity: &Identity, commit: &str) -> Result<GroupChange> {
    let (provider, mut mls) = group.load()?;
    let message = private_message(commit, group, mls.epoch().as_u64())?;
    let before = leaves(&mls)?;
    let processed = mls
        .process_message_with_lifetime_policy(&provider, message, LeafNodeLifetimePolicy::Skip)
        .map_err(|_| GroupError::DecryptionFailed)?;
    let Sender::Member(index) = *processed.sender() else {
        return Err(GroupError::Rejected);
    };
    let note: Note = serde_json::from_slice(processed.aad()).map_err(|_| GroupError::Rejected)?;
    let ProcessedMessageContent::StagedCommitMessage(staged) = processed.into_content() else {
        return Err(GroupError::Rejected);
    };
    let author = before.iter().find(|l| l.index == index).ok_or(GroupError::Rejected)?;

    let mut added = Vec::new();
    let mut removed = Vec::new();
    for queued in staged.queued_proposals() {
        match queued.proposal() {
            Proposal::Add(add) => {
                let leaf = add.key_package().leaf_node();
                added.push(parse_leaf(leaf.credential(), leaf.signature_key().as_slice())?.device);
            }
            Proposal::Remove(remove) => {
                let gone = before.iter().find(|l| l.index == remove.removed());
                removed.push(gone.ok_or(GroupError::Rejected)?.device.clone());
            }
            // Grubun kurallarını ya da başkasının yaprağını değiştiren hiçbir öneri kullanılmaz.
            _ => return Err(GroupError::Rejected),
        }
    }
    // Commit yapan, anahtarını yenilerken başka bir kimliğe bürünemesin.
    if let Some(leaf) = staged.update_path_leaf_node() {
        let leaf = parse_leaf(leaf.credential(), leaf.signature_key().as_slice())?;
        if leaf.device != author.device || leaf.ed25519 != author.ed25519 {
            return Err(GroupError::Rejected);
        }
    }

    let author = author.device.clone();
    let removed_me = staged.self_removed();
    mls.merge_staged_commit(&provider, *staged).map_err(|_| GroupError::Failed)?;
    let mut users = group.head.users.clone();
    let mut gone = Vec::new();
    if !removed_me {
        let now_in: BTreeSet<_> = unique_leaves(&mls)?.into_iter().map(|l| l.device.user_id).collect();
        users.retain(|u| now_in.contains(u) || !note.left.contains(u));
        let was = |u: &&String| group.head.users.contains(*u) || group.head.invited.iter().any(|i| i.contains(*u));
        gone.extend(note.left.iter().filter(|u| !now_in.contains(*u)).filter(was).cloned());
        // İlk görülen liste alınır, sonrakiler onu yalnızca kısaltabilir.
        let known = match (group.head.invited.take(), note.invited) {
            (Some(mine), Some(theirs)) => Some(mine.intersection(&theirs).cloned().collect()),
            (mine, theirs) => mine.or(theirs),
        };
        group.head.invited = known.map(|list: BTreeSet<String>| {
            list.into_iter().filter(|u| !now_in.contains(u) && !note.left.contains(u)).collect()
        });
        users.extend(now_in);
    } else {
        users.remove(&identity.user_id);
        gone.push(identity.user_id.clone());
    }
    let change = GroupChange {
        conversation_id: group.head.conversation.clone(),
        generation: group.head.generation,
        epoch: mls.epoch().as_u64(),
        by: author,
        added,
        removed,
        users_added: users.difference(&group.head.users).cloned().collect(),
        users_removed: gone,
        joined: false,
        reset: false,
        removed_me,
    };
    group.head.users = users;
    if !removed_me {
        group.head.track(leaves(&mls)?, mls.epoch().as_u64());
        group.store(provider, &mls)?;
    }
    Ok(change)
}

fn check_package(
    identity: &Identity,
    provider: &Provider,
    device: &GroupDevice,
    content: &str,
) -> Result<KeyPackage> {
    let known = identity
        .peers
        .get(&device.user_id)
        .and_then(|list| list.iter().find(|k| k.curve25519 == device.curve25519 && k.active))
        .ok_or(GroupError::UnknownDevice)?;
    if !known.trusted {
        return Err(GroupError::UntrustedDevice);
    }
    let bytes = decode(content)?;
    let package = KeyPackageIn::tls_deserialize_exact(&bytes)
        .map_err(|_| GroupError::InvalidPackage)?
        .validate(provider.crypto(), ProtocolVersion::Mls10)
        .map_err(|_| GroupError::InvalidPackage)?;
    let leaf = package.leaf_node();
    let leaf = parse_leaf(leaf.credential(), leaf.signature_key().as_slice())
        .map_err(|_| GroupError::InvalidPackage)?;
    // Paketi rehberde sabitlenmiş cihaz imzalamış olmalı; sunucu kendininkini koyamasın.
    if package.ciphersuite() != SUITE || leaf.device != *device || leaf.ed25519 != known.ed25519 {
        return Err(GroupError::InvalidPackage);
    }
    Ok(package)
}

fn new_package(identity: &Identity, last_resort: bool) -> Result<Package> {
    let provider = Provider::new(Entries::new());
    let mut builder = KeyPackage::builder().leaf_node_capabilities(capabilities());
    if last_resort {
        builder = builder.mark_as_last_resort();
    }
    let bundle = builder
        .build(SUITE, &provider, &DeviceSigner(identity), credential(identity))
        .map_err(|_| GroupError::Failed)?;
    let package = bundle.key_package();
    let id = package.hash_ref(provider.crypto()).map_err(|_| GroupError::Failed)?;
    let content = package.tls_serialize_detached().map_err(|_| GroupError::Failed)?;
    Ok(Package {
        id: base64_encode(id.as_slice()),
        content: base64_encode(content),
        last_resort,
        published: false,
        made_at: now(),
        entries: provider.into_entries(),
    })
}

fn own_device(identity: &Identity) -> GroupDevice {
    GroupDevice {
        user_id: identity.user_id.clone(),
        curve25519: identity.device.identity_keys().curve25519,
    }
}

fn credential(identity: &Identity) -> CredentialWithKey {
    let GroupDevice { user_id, curve25519 } = own_device(identity);
    CredentialWithKey {
        credential: BasicCredential::new(format!("{user_id}:{curve25519}").into_bytes()).into(),
        signature_key: identity.device.account.ed25519_key().as_bytes().to_vec().into(),
    }
}

fn parse_credential(credential: &Credential) -> Result<GroupDevice> {
    let basic = BasicCredential::try_from(credential.clone()).map_err(|_| GroupError::Rejected)?;
    let text = std::str::from_utf8(basic.identity()).map_err(|_| GroupError::Rejected)?;
    let (user, curve) = text.split_once(':').ok_or(GroupError::Rejected)?;
    let canonical = vodozemac::Curve25519PublicKey::from_base64(curve).map(|k| k.to_base64());
    if user.is_empty() || user != normalize(user) || canonical.ok().as_deref() != Some(curve) {
        return Err(GroupError::Rejected);
    }
    Ok(GroupDevice { user_id: user.to_owned(), curve25519: curve.to_owned() })
}

fn parse_leaf(credential: &Credential, signature_key: &[u8]) -> Result<Leaf> {
    Ok(Leaf {
        device: parse_credential(credential)?,
        ed25519: base64_encode(signature_key),
        index: LeafNodeIndex::new(0),
    })
}

fn leaves(mls: &MlsGroup) -> Result<Vec<Leaf>> {
    mls.members()
        .map(|m| Ok(Leaf { index: m.index, ..parse_leaf(&m.credential, &m.signature_key)? }))
        .collect()
}

/// Aynı cihaz ağaçta iki kez görünemez; ikincisi çıkarılsa da okumayı sürdürürdü.
fn unique_leaves(mls: &MlsGroup) -> Result<Vec<Leaf>> {
    let all = leaves(mls)?;
    let distinct: BTreeSet<_> = all.iter().map(|l| &l.device).collect();
    if distinct.len() != all.len() {
        return Err(GroupError::Rejected);
    }
    Ok(all)
}

fn status(identity: &Identity, leaf: &Leaf) -> LeafStatus {
    if leaf.device == own_device(identity) {
        let own = identity.device.identity_keys().ed25519;
        return if leaf.ed25519 == own { LeafStatus::Trusted } else { LeafStatus::Unknown };
    }
    let known = identity
        .peers
        .get(&leaf.device.user_id)
        .and_then(|list| list.iter().find(|k| k.curve25519 == leaf.device.curve25519));
    match known {
        Some(k) if k.ed25519 != leaf.ed25519 => LeafStatus::Unknown,
        Some(k) if !k.active => LeafStatus::Gone,
        Some(k) if !k.trusted => LeafStatus::Waiting,
        Some(_) => LeafStatus::Trusted,
        None => LeafStatus::Unknown,
    }
}

fn capabilities() -> Capabilities {
    Capabilities::builder()
        .versions(vec![ProtocolVersion::Mls10])
        .ciphersuites(vec![SUITE])
        .extensions(vec![ExtensionType::LastResort])
        .proposals(Vec::new())
        .credentials(vec![CredentialType::Basic])
        .build()
}

fn ratchet_config() -> SenderRatchetConfiguration {
    // Sıra sunucudan gelir ama çöken gönderici numara atlatır, teslimat da boşluk bırakabilir.
    SenderRatchetConfiguration::new(100, 10_000)
}

fn join_config() -> MlsGroupJoinConfig {
    MlsGroupJoinConfig::builder()
        .wire_format_policy(PURE_CIPHERTEXT_WIRE_FORMAT_POLICY)
        .padding_size(PADDING)
        .max_past_epochs(PAST_EPOCHS)
        .use_ratchet_tree_extension(true)
        .sender_ratchet_configuration(ratchet_config())
        .build()
}

fn group_id(conversation: &str, generation: u32) -> GroupId {
    GroupId::from_slice(format!("{conversation}:{generation}").as_bytes())
}

fn decode(content: &str) -> Result<Vec<u8>> {
    if content.len() > MAX_INPUT {
        return Err(GroupError::InvalidMessage);
    }
    base64_decode(content).map_err(|_| GroupError::InvalidMessage)
}

fn parse(content: &str) -> Result<MlsMessageIn> {
    MlsMessageIn::tls_deserialize_exact(decode(content)?).map_err(|_| GroupError::InvalidMessage)
}

fn private_message(content: &str, group: &Group, epoch: u64) -> Result<ProtocolMessage> {
    let MlsMessageBodyIn::PrivateMessage(message) = parse(content)?.extract() else {
        return Err(GroupError::InvalidMessage);
    };
    let message = ProtocolMessage::from(message);
    if *message.group_id() != group_id(&group.head.conversation, group.head.generation)
        || message.epoch().as_u64() != epoch
    {
        return Err(GroupError::ContextMismatch);
    }
    Ok(message)
}

fn part_name(creating: bool, id: &str) -> String {
    format!("{}:{id}", if creating { "new" } else { "group" })
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Saklama anahtarı Olm durumunu da şifreler; aynı anahtar iki şifrede kullanılmasın.
fn cipher(key: &[u8]) -> Result<XChaCha20Poly1305> {
    if key.len() != PICKLE_KEY_LEN {
        return Err(GroupError::InvalidKey);
    }
    let derived = Sha256::new().chain_update("mimir-group-state:1").chain_update(key).finalize();
    XChaCha20Poly1305::new_from_slice(&derived).map_err(|_| GroupError::InvalidKey)
}

fn seal(cipher: &XChaCha20Poly1305, name: &str, plain: &[u8]) -> Result<String> {
    let nonce: [u8; 24] = RustCrypto::default().random_array().map_err(|_| GroupError::Failed)?;
    let sealed = cipher
        .encrypt(&XNonce::from(nonce), Sealed { msg: plain, aad: name.as_bytes() })
        .map_err(|_| GroupError::Failed)?;
    let mut out = vec![STATE_VERSION];
    out.extend(nonce);
    out.extend(sealed);
    Ok(base64_encode(out))
}

fn unseal(cipher: &XChaCha20Poly1305, name: &str, value: &str) -> Result<Vec<u8>> {
    let bytes = base64_decode(value).map_err(|_| GroupError::InvalidState)?;
    let (version, rest) = bytes.split_first().ok_or(GroupError::InvalidState)?;
    let (nonce, sealed) = rest.split_first_chunk::<24>().ok_or(GroupError::InvalidState)?;
    if *version != STATE_VERSION {
        return Err(GroupError::InvalidState);
    }
    cipher
        .decrypt(&XNonce::from(*nonce), Sealed { msg: sealed, aad: name.as_bytes() })
        .map_err(|_| GroupError::InvalidState)
}

mod entries_b64 {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(entries: &Entries, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_seq(entries.iter().map(|(k, v)| (base64_encode(k), base64_encode(v))))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Entries, D::Error> {
        Vec::<(String, String)>::deserialize(d)?
            .into_iter()
            .map(|(k, v)| Ok((base64_decode(k)?, base64_decode(v)?)))
            .collect::<std::result::Result<_, vodozemac::Base64DecodeError>>()
            .map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests;
