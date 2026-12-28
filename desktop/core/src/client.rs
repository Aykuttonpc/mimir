//! İstemcinin davranışı: giriş, cihaz kaydı, eşitleme, gönderme ve güven kararları.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use mimir_crypto::group_flow::{is_group_envelope, GroupCore};
use mimir_crypto::{
    body_kind, body_preview, is_sealed, open_photo, photo_body, seal_photo, text_body, ApprovedBy, BodyKind, CallCore,
    ClaimedKey, CryptoError, CryptoMachine, DirectoryDevice, GroupMachine, Item, ItemKind, PeerTrust, PhotoNote,
    SignedOneTimeKey,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::api::{now_ms, parse_ms, Api, VersionView};
use crate::photo::{self, PhotoView, Photos};
use crate::room::Quiet;
use crate::store::{Row, Store, Stored};
use crate::{Error, Result};

const MACHINE: &str = "machine";
const ME: &str = "me";
const CONVERSATIONS: &str = "conversations";
const DEVICE_ID: &str = "deviceId";

const KEY_POOL: u32 = 50;
const KEY_POOL_LOW: u32 = 20;
const DIRECTORY_TTL: Duration = Duration::from_secs(60);
const MAX_TEXT: usize = 4_000;
const PAGE: usize = 100;
const FALLBACK_AT: &str = "fallback_at";
const AVATARS: &str = "avatars";
/// Mühürlü anahtarın sohbet yerine taşıdığı ad; bir mesaj zarfı fotoğraf anahtarı sayılamaz.
const AVATAR_CONTEXT: &str = "avatar";
const AVATAR_MAX_SIDE: u32 = 512;
const AVATAR_MAX_BYTES: u32 = 96 * 1024;
const FALLBACK_MAX_AGE_MS: i64 = 7 * 24 * 60 * 60 * 1_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Me {
    pub id: String,
    pub username: String,
    pub friend_key: Option<String>,
    /// Yalnızca panelin görünmesini belirler; yetkiyi sunucu denetler.
    #[serde(default)]
    pub is_admin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingUser {
    pub id: String,
    pub username: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Invitation {
    pub id: String,
    pub note: Option<String>,
    pub expires_at_ms: i64,
    pub redeemed_by: Option<String>,
    /// Active, Used ya da Expired
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewInvitation {
    pub token: String,
    pub expires_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Conversation {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    name: Option<String>,
    other_user_id: Option<String>,
    other_username: Option<String>,
    member_count: u32,
    #[serde(default)]
    pomodoro: bool,
}

impl Conversation {
    fn is_direct(&self) -> bool {
        self.kind == "Dm"
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationView {
    pub id: String,
    pub title: String,
    pub direct: bool,
    pub pomodoro: bool,
    pub peer: Option<String>,
    pub member_count: u32,
    /// Birebir her zaman şifreli; grup, bütün üyeler hazır olup çevrildiyse.
    pub encrypted: bool,
    pub last_text: Option<String>,
    pub last_at_ms: Option<i64>,
    pub unread: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageView {
    pub id: String,
    pub sender: String,
    pub mine: bool,
    /// Fotoğrafta "Fotoğraf"; ham gövde anahtarı taşır, arayüze çıkmaz.
    pub body: String,
    pub photo: Option<PhotoView>,
    /// `Stored::status`; "notice" ise kişi yazmamıştır, `body` üyelik değişikliğini anlatır.
    pub status: String,
    pub edited: bool,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Friend {
    pub user_id: String,
    pub username: String,
    pub is_online: bool,
    /// Paylaşmıyorsa ya da hiç görülmediyse boş.
    #[serde(default, rename(deserialize = "lastSeenAt"), deserialize_with = "optional_ms")]
    pub last_seen_at_ms: Option<i64>,
}

fn optional_ms<'de, D: serde::Deserializer<'de>>(from: D) -> std::result::Result<Option<i64>, D::Error> {
    Ok(Option::<String>::deserialize(from)?.map(|at| parse_ms(&at)).filter(|ms| *ms > 0))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub friend_key: Option<String>,
    pub share_last_seen: bool,
    pub share_read_receipts: bool,
}

/// Tek kullanımlık arkadaşlık bağlantısı.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendCode {
    pub url: String,
    pub expires_at_ms: i64,
    /// QR'ın satırları; "1" koyu, "0" açık kare. Yalnızca yüz yüze kodda dolu.
    pub qr: Vec<String>,
}

/// Profil fotoğrafı; resim base64 JPEG'dir.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Avatar {
    pub user_id: String,
    pub username: String,
    pub version: String,
    #[serde(default)]
    pub jpeg: String,
}

/// Cihazda saklanan fotoğraf; `note` anahtarı taşır ve ekrana verilmez.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct KeptAvatar {
    seen: Avatar,
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedAvatar {
    user_id: String,
    username: String,
    version: String,
    key: Option<String>,
}

#[derive(Deserialize)]
struct AvatarData {
    version: String,
    data: String,
}

#[derive(Deserialize)]
struct MissingAvatarKeys {
    version: Option<String>,
    devices: Vec<MissingDevice>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MissingDevice {
    user_id: String,
    device_id: String,
    curve25519: String,
}

fn avatar_fits(note: &PhotoNote) -> bool {
    note.width <= AVATAR_MAX_SIDE && note.height <= AVATAR_MAX_SIDE && note.size <= AVATAR_MAX_BYTES
}

fn avatar_note(body: &str, version: &str) -> Option<PhotoNote> {
    match body_kind(body.to_owned()) {
        BodyKind::Photo { note } if note.id == version && avatar_fits(&note) => Some(note),
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendRequest {
    pub id: String,
    pub other_username: String,
    pub direction: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub device_id: String,
    pub curve25519: String,
    pub label: String,
    pub trusted: bool,
    pub this_device: bool,
    /// Kendi öbür cihazımla ortak kod; iki ekranda aynıysa araya giren yoktur.
    pub code: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityView {
    /// "none" | "trusted" | "newDevice" | "changed"
    pub trust: &'static str,
    pub safety_number: Option<String>,
    pub devices: Vec<DeviceView>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
    pub received: u32,
    /// Onaylanmamış cihazdan geldiği için bekleyen mesajların göndericileri.
    pub blocked: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnDevice {
    device_id: String,
    one_time_key_count: u32,
    has_fallback_key: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedDevice {
    device_id: String,
    curve25519: String,
    ed25519: String,
    label: String,
    signature: String,
    approved_by: Option<ListedApproval>,
}

#[derive(Deserialize)]
struct ListedApproval {
    ed25519: String,
    signature: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaimedDevice {
    curve25519: String,
    one_time_key: Option<ClaimedOneTimeKey>,
}

#[derive(Deserialize)]
struct ClaimedOneTimeKey {
    key: String,
    signature: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Pending {
    seq: i64,
    pub(crate) id: String,
    pub(crate) conversation_id: String,
    pub(crate) sender_id: String,
    pub(crate) content: String,
    created_at: String,
    edited_at: Option<String>,
    deleted_at: Option<String>,
    unread: bool,
}

pub(crate) struct Session {
    pub(crate) me: Me,
    pub(crate) machine: Arc<CryptoMachine>,
    pub(crate) groups: Arc<GroupMachine>,
    pub(crate) flow: GroupCore,
}

pub struct Client {
    pub(crate) api: Api,
    pub(crate) store: Arc<Store>,
    session: Mutex<Option<Arc<Session>>>,
    directory_age: Mutex<HashMap<String, Instant>>,
    /// Şifreleme durumunu değiştiren işler sırayla yürür: diske eski durum yazılmasın.
    work: Mutex<()>,
    pub(crate) photos: Photos,
    pub(crate) quiet: Mutex<Quiet>,
    /// Gönderirken yapılan eşitlemede gelen mesajlar; bir sonraki `sync` bildirir.
    carried: Mutex<SyncResult>,
    /// Bu cihazın şu an içinde olduğu grup araması.
    pub(crate) call_session: Mutex<Option<String>>,
    pub(crate) call: Mutex<Option<(CallCore, Instant)>>,
    /// Sunucuya gidecek "yazıyor" haberleri; her sohbetin yalnızca son hâli.
    typing: Mutex<HashMap<String, bool>>,
    /// Sunucunun haber kanalı şu an açık mı.
    pub(crate) online: AtomicBool,
}

impl Client {
    pub fn new(base: &str, store: Arc<Store>) -> Result<Self> {
        let client = Self {
            api: Api::new(base, store.clone())?,
            store,
            session: Mutex::new(None),
            directory_age: Mutex::new(HashMap::new()),
            work: Mutex::new(()),
            photos: Photos::default(),
            quiet: Mutex::default(),
            carried: Mutex::default(),
            call_session: Mutex::default(),
            call: Mutex::default(),
            typing: Mutex::default(),
            online: AtomicBool::new(false),
        };
        if let Some(me) = client.store.get::<Me>(ME)? {
            // Kayıt yenilenmeden yazılan ilk grup mesajı da hangi cihazdan geldiğini söylesin.
            client.api.set_device_id(client.store.get(DEVICE_ID)?);
            client.load(me)?;
        }
        Ok(client)
    }

    pub fn base(&self) -> &str {
        self.api.base()
    }

    pub fn version(&self) -> Result<VersionView> {
        self.api.version()
    }

    pub fn access_token(&self) -> Result<String> {
        self.api.access_token(None)
    }

    pub fn online(&self) -> bool {
        self.online.load(Ordering::Relaxed)
    }

    /// Yerel kayıt durabilir ama sunucu oturumu kapatmış olabilir.
    pub fn signed_in(&self) -> bool {
        self.api.signed_in() && self.session.lock().unwrap().is_some()
    }

    pub fn me(&self) -> Option<Me> {
        self.session.lock().unwrap().as_ref().map(|s| s.me.clone())
    }

    /// `me` gibi, ama arkadaşlık anahtarının yenilenmiş hâliyle.
    pub fn account(&self) -> Option<Me> {
        let me = self.me()?;
        Some(self.store.get::<Me>(ME).ok().flatten().unwrap_or(me))
    }

    /// Hesap e-posta doğrulaması ve yönetici onayından sonra açılır; bu yüzden oturum başlatmaz.
    pub fn register(&self, invite: &str, email: &str, username: &str, password: &str) -> Result<()> {
        self.api.register(invite.trim(), email.trim(), username.trim(), password)
    }

    pub fn forgot_password(&self, account: &str) -> Result<()> {
        self.api.forgot_password(account.trim())
    }

    pub fn reset_password(&self, account: &str, code: &str, new: &str) -> Result<String> {
        self.api.reset_password(account.trim(), code.trim(), new)
    }

    pub fn login(&self, username: &str, password: &str) -> Result<Me> {
        self.api.login(username.trim(), password)?;
        let me: Me = self.api.call("GET", "api/me", None)?;
        if let Some(previous) = self.store.get::<Me>(ME)? {
            if previous.id != me.id {
                self.api.logout();
                return Err(Error::OtherAccount);
            }
        }
        self.store.put(ME, &me)?;
        self.load(me.clone())?;
        self.start()?;
        Ok(me)
    }

    /// Cihazı sunucudan kaldırır ve bu cihazdaki her şeyi siler.
    pub fn logout(&self) -> Result<()> {
        let _guard = self.lock();
        if let Ok(session) = self.session() {
            let own = session.machine.identity_keys().curve25519;
            if let Ok(listed) = self.fetch_devices(&session.me.id) {
                for d in listed.iter().filter(|d| d.curve25519 == own) {
                    let _ = self.api.send("DELETE", &format!("api/keys/devices/{}", d.device_id), None);
                }
            }
        }
        self.api.logout();
        self.forget()
    }

    /// Şifre yanlışsa ya da ağ koptuysa cihazdaki hiçbir şeye dokunulmaz.
    pub fn delete_account(&self, password: &str) -> Result<()> {
        self.api.send("POST", "api/me/delete", Some(json!({ "password": password })))?;
        let _guard = self.lock();
        self.api.logout();
        self.forget()
    }

    fn forget(&self) -> Result<()> {
        self.api.set_device_id(None);
        *self.session.lock().unwrap() = None;
        self.directory_age.lock().unwrap().clear();
        *self.carried.lock().unwrap() = SyncResult::default();
        self.typing.lock().unwrap().clear();
        self.forget_waiting_photos();
        self.store.wipe()
    }

    fn load(&self, me: Me) -> Result<()> {
        let machine = match self.store.get::<String>(MACHINE)? {
            Some(state) => CryptoMachine::restore(state, self.store.key())?,
            None => {
                let machine = CryptoMachine::create(me.id.clone());
                self.store.put(MACHINE, &machine.export_state(self.store.key())?)?;
                machine
            }
        };
        let groups = GroupMachine::restore(machine.clone(), self.store.parts()?, self.store.key())?;
        let flow = GroupCore::new(machine.clone(), groups.clone(), self.store.key());
        *self.session.lock().unwrap() = Some(Arc::new(Session { me, machine, groups, flow }));
        Ok(())
    }

    pub(crate) fn session(&self) -> Result<Arc<Session>> {
        self.session.lock().unwrap().clone().ok_or(Error::SignedOut)
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, ()> {
        self.work.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn persist(&self, machine: &CryptoMachine) -> Result<()> {
        self.store.put(MACHINE, &machine.export_state(self.store.key())?)
    }

    /// Cihazı kaydeder ve anahtar havuzunu tamamlar. Her açılışta çağrılır, tekrarı zararsızdır.
    pub fn start(&self) -> Result<()> {
        let _guard = self.lock();
        let session = self.session()?;
        let machine = &session.machine;
        let keys = machine.identity_keys();
        let own: OwnDevice = self.api.call(
            "POST",
            "api/keys/devices",
            Some(json!({
                "curve25519": keys.curve25519, "ed25519": keys.ed25519,
                "label": device_label(), "signature": machine.registration_signature(),
            })),
        )?;
        // Başlığa yazılamayan bir kimlik, yeniden kayıt dahil sonraki bütün istekleri düşürürdü.
        if own.device_id.is_empty() || !own.device_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(Error::Refused(200, "unexpected_reply".into()));
        }
        self.api.set_device_id(Some(own.device_id.clone()));
        self.store.put(DEVICE_ID, &own.device_id)?;

        if own.one_time_key_count < KEY_POOL_LOW {
            if machine.unpublished_one_time_keys().is_empty() {
                machine.generate_one_time_keys(KEY_POOL - own.one_time_key_count);
            }
            // Özel yarısı saklanmadan yüklenen anahtarla gelen mesaj çözülemezdi.
            self.persist(machine)?;
            let keys: Vec<Value> = machine.unpublished_one_time_keys().iter().map(key_json).collect();
            let path = format!("api/keys/devices/{}/one-time-keys", own.device_id);
            self.api.send("POST", &path, Some(json!({ "keys": keys })))?;
        }
        // Yedek anahtar yenilenmezse ele geçirilen cihaz, onunla açılmış bütün eski oturumları çözdürür.
        let rotated: i64 = self.store.get(FALLBACK_AT)?.unwrap_or(0);
        if !own.has_fallback_key || !(0..FALLBACK_MAX_AGE_MS).contains(&(now_ms() - rotated)) {
            let key = machine.unpublished_fallback_key().or_else(|| machine.generate_fallback_key());
            self.persist(machine)?;
            if let Some(key) = key {
                let path = format!("api/keys/devices/{}/fallback-key", own.device_id);
                self.api.send("PUT", &path, Some(key_json(&key)))?;
                self.store.put(FALLBACK_AT, &now_ms())?;
            }
        }
        machine.mark_keys_as_published();
        self.persist(machine)?;
        self.refresh_directory(&session, &session.me.id, true)?;
        self.publish_key_packages(&session)
    }

    fn fetch_devices(&self, user: &str) -> Result<Vec<ListedDevice>> {
        self.api.call("GET", &format!("api/keys/users/{user}/devices"), None)
    }

    pub(crate) fn refresh_directory(&self, session: &Session, user: &str, force: bool) -> Result<PeerTrust> {
        let fresh = self.directory_age.lock().unwrap().get(user).is_some_and(|t| t.elapsed() < DIRECTORY_TTL);
        if fresh && !force {
            return Ok(session.machine.trust(user.to_owned()));
        }
        let listed = self.fetch_devices(user)?;
        self.apply_directory(session, user, &listed)
    }

    fn apply_directory(&self, session: &Session, user: &str, listed: &[ListedDevice]) -> Result<PeerTrust> {
        let devices = listed
            .iter()
            .map(|d| DirectoryDevice {
                curve25519: d.curve25519.clone(),
                ed25519: d.ed25519.clone(),
                signature: d.signature.clone(),
                approved_by: d.approved_by.as_ref().map(|a| ApprovedBy {
                    ed25519: a.ed25519.clone(),
                    signature: a.signature.clone(),
                }),
            })
            .collect();
        let trust = session.machine.update_directory(user.to_owned(), devices);
        self.persist(&session.machine)?;
        self.directory_age.lock().unwrap().insert(user.to_owned(), Instant::now());
        Ok(trust)
    }

    // ───────────── Sohbetler ─────────────

    pub(crate) fn load_conversations(&self, session: &Session) -> Result<Vec<Conversation>> {
        let mut list: Vec<Conversation> = self.api.call("GET", "api/conversations", None)?;
        let agrees = |c: &Conversation| match &c.other_user_id {
            Some(peer) if c.is_direct() => session.machine.remember_direct(c.id.clone(), peer.clone()).is_ok(),
            _ => true,
        };
        if !list.iter().all(agrees) {
            // Karşı tarafı değiştirilen sohbet bildiğimiz hâliyle kalır, ötekileri de durdurmaz.
            let known = self.cached_conversations()?;
            list = list
                .into_iter()
                .filter_map(|c| if agrees(&c) { Some(c) } else { known.iter().find(|k| k.id == c.id && agrees(k)).cloned() })
                .collect();
        }
        self.persist(&session.machine)?;
        // Silinen ya da çıkılan grubun mesajları görünmeden cihazda kalmasın.
        for gone in self.cached_conversations()?.iter().filter(|o| !o.is_direct() && !list.iter().any(|c| c.id == o.id)) {
            self.store.delete_conversation(&gone.id)?;
            session.groups.forget(gone.id.clone());
        }
        self.save_groups(session)?;
        self.store.put(CONVERSATIONS, &list)?;
        Ok(list)
    }

    fn cached_conversations(&self) -> Result<Vec<Conversation>> {
        Ok(self.store.get(CONVERSATIONS)?.unwrap_or_default())
    }

    fn conversation(&self, session: &Session, id: &str) -> Result<Conversation> {
        if let Some(c) = self.cached_conversations()?.into_iter().find(|c| c.id == id) {
            return Ok(c);
        }
        self.load_conversations(session)?.into_iter().find(|c| c.id == id).ok_or(Error::NotFound)
    }

    pub fn refresh_conversations(&self) -> Result<()> {
        let _guard = self.lock();
        self.load_conversations(&*self.session()?).map(|_| ())
    }

    /// Yerel kayıttan, en yeni üstte. Ağ gerektirmez.
    pub fn conversations(&self) -> Result<Vec<ConversationView>> {
        let groups = self.session()?.groups.clone();
        let mut views = Vec::new();
        for c in self.cached_conversations()? {
            let last = self.store.page(&c.id, None, 1)?.pop();
            views.push(ConversationView {
                unread: self.store.unread_count(&c.id)?,
                title: c.other_username.clone().or(c.name.clone()).unwrap_or_else(|| "Grup".into()),
                direct: c.is_direct(),
                encrypted: c.is_direct() || groups.is_encrypted(c.id.clone()),
                pomodoro: c.pomodoro,
                peer: c.other_user_id,
                member_count: c.member_count,
                last_at_ms: last.as_ref().map(|r| r.created_at_ms),
                last_text: last.map(|r| body_preview(r.data.body)),
                id: c.id,
            });
        }
        views.sort_by_key(|v| std::cmp::Reverse(v.last_at_ms));
        Ok(views)
    }

    pub fn open_direct(&self, friend: &str) -> Result<String> {
        let _guard = self.lock();
        let session = self.session()?;
        let reply: Value = self.api.call(
            "POST",
            "api/conversations",
            Some(json!({ "type": "Dm", "memberIds": [friend] })),
        )?;
        let id = reply["id"].as_str().ok_or(Error::NotFound)?.to_owned();
        // Türü ve karşı tarafı biz biliyoruz: sunucu grup gösterip düz metin gönderttiremesin.
        session.machine.remember_direct(id.clone(), friend.to_owned())?;
        self.load_conversations(&session)?;
        Ok(id)
    }

    pub fn messages(&self, conversation: &str, before: Option<i64>) -> Result<Vec<MessageView>> {
        let me = self.session()?.me.id.clone();
        let rows = self.store.page(conversation, before, 60)?;
        Ok(rows
            .into_iter()
            .map(|r| MessageView {
                mine: r.data.sender == me,
                photo: photo::view(&r),
                status: self.shown_status(&r),
                id: r.id,
                sender: r.data.sender,
                body: body_preview(r.data.body),
                edited: r.data.edited,
                created_at_ms: r.created_at_ms,
            })
            .collect())
    }

    pub fn mark_read(&self, conversation: &str) -> Result<()> {
        if self.store.mark_read(conversation)? {
            self.api.send("POST", &format!("api/conversations/{conversation}/read"), None)?;
        }
        Ok(())
    }

    // ───────────── Eşitleme ─────────────

    pub fn sync(&self) -> Result<SyncResult> {
        let _guard = self.lock();
        let session = self.session()?;
        // Önceki turda bekleyenler artık onaylanmış olabilir; bu tur yeniden sayar.
        self.carried.lock().unwrap().blocked.clear();
        let waiting = self.sync_all(&session)?;
        let mut result = std::mem::take(&mut *self.carried.lock().unwrap());
        result.blocked.extend(waiting.into_iter().filter(|u| !result.blocked.contains(u)).collect::<Vec<_>>());
        Ok(result)
    }

    pub(crate) fn drain_pages(&self, session: &Session) -> Result<()> {
        let mut after = 0;
        loop {
            let path = format!("api/messages/pending?limit={PAGE}&after={after}");
            let mut pending: Vec<Pending> = self.api.call("GET", &path, None)?;
            // Sunucu sayfayı boyuta göre kısaltabilir ve eskisi imleci tanımaz; bitiş yalnızca yeni satır kalmamasıdır.
            pending.retain(|row| row.seq > after);
            let Some(last) = pending.iter().map(|row| row.seq).max() else { return Ok(()) };
            after = last;
            let mut done = Vec::new();
            for row in &pending {
                match self.receive(session, row) {
                    Ok(new) => {
                        self.carried.lock().unwrap().received += u32::from(new);
                        if !self.wait_photo(row.seq, &row.id)? {
                            done.push(row.seq);
                        }
                    }
                    // Mesaj sunucuda bekler; öteki sohbetlerin mesajlarını durdurmaz.
                    Err(Error::NeedsApproval) => {
                        // Grupta onay bekleyen, mesajı yazan olmayabilir; onu grup eşitlemesi bildirir.
                        let blocked = &mut self.carried.lock().unwrap().blocked;
                        if !is_group_envelope(&row.content) && !blocked.contains(&row.sender_id) {
                            blocked.push(row.sender_id.clone());
                        }
                    }
                    Err(e) => {
                        self.finish(session, &done)?;
                        return Err(e);
                    }
                }
            }
            self.finish(session, &done)?;
        }
    }

    // Sıra önemli: mesaj → şifreleme durumu → alındı. Arada kapanırsa mesaj yeniden çözülebilir.
    fn finish(&self, session: &Session, done: &[i64]) -> Result<()> {
        self.persist(&session.machine)?;
        self.save_groups(session)?;
        if done.is_empty() {
            return Ok(());
        }
        self.api.send("POST", "api/messages/ack", Some(json!({ "seqs": done })))?;
        Ok(())
    }

    fn receive(&self, session: &Session, row: &Pending) -> Result<bool> {
        let local = self.store.find(&row.id)?;
        // Gönderen, kendi mesajını bile başka bir sohbete taşıyamaz.
        if local.as_ref().is_some_and(|l| l.conversation != row.conversation_id) {
            return Ok(false);
        }
        if row.deleted_at.is_some() {
            if local.is_some_and(|l| l.data.sender == row.sender_id) {
                self.store.delete(&row.id)?;
            }
            return Ok(false);
        }
        if local.as_ref().is_some_and(|l| {
            l.data.sender != row.sender_id || (row.edited_at.is_none() && l.data.status != "unreadable")
        }) {
            return Ok(false);
        }

        let direct = self.is_direct(session, &row.conversation_id)?;
        let unreadable = (String::new(), "unreadable", false, 0);
        let (body, status, edited, written_at_ms) = if is_sealed(&row.content) {
            // Grup zarfı birebir çözücüye hiç verilmez: o, sohbeti birebir diye sabitlerdi. Gruba konan
            // birebir zarf da açılmaz: grup birebir sayılır ve bir daha kullanılamazdı.
            let opened = match (is_group_envelope(&row.content), direct) {
                (true, Some(true)) | (false, Some(false)) => Err(Error::NotFound),
                (true, _) => self.open_group(session, row),
                (false, _) => self.open(session, row),
            };
            match opened {
                Ok(item) if matches!(item.kind, ItemKind::Message | ItemKind::Edit) => {
                    (item.body, "received", item.kind == ItemKind::Edit, item.sent_at_ms)
                }
                Err(e @ (Error::NeedsApproval | Error::Network | Error::SignedOut | Error::DeviceRemoved)) => return Err(e),
                Err(e @ (Error::Storage(_) | Error::UpgradeRequired | Error::Refused(..))) => return Err(e),
                _ => unreadable,
            }
        } else if direct == Some(false) && !session.groups.is_encrypted(row.conversation_id.clone()) {
            let at = row.edited_at.as_deref().unwrap_or(&row.created_at);
            (row.content.clone(), "received", row.edited_at.is_some(), parse_ms(at))
        } else {
            // Şifreli sohbette açık metin: sunucu kendi yazdığını karşı tarafınmış gibi gösteremesin.
            unreadable
        };

        if let Some(local) = &local {
            let usable = local.data.status != "unreadable";
            if status == "unreadable" || (usable && written_at_ms <= local.data.written_at_ms) {
                return Ok(false);
            }
        }
        let mine = row.sender_id == session.me.id;
        self.store.save(&Row {
            id: row.id.clone(),
            conversation: row.conversation_id.clone(),
            created_at_ms: local.as_ref().map_or_else(|| parse_ms(&row.created_at), |l| l.created_at_ms),
            unread: local.as_ref().map_or(row.unread && !mine, |l| l.unread),
            data: Stored {
                sender: row.sender_id.clone(),
                body,
                status: if mine && status == "received" { "sent".into() } else { status.into() },
                edited,
                written_at_ms,
            },
        })?;
        // Odaktaki grubun mesajı kaydedilir ama haber verilmez; molada toplu söylenir.
        Ok(local.is_none() && !mine && !self.quiet.lock().unwrap().hold(&row.conversation_id))
    }

    /// Listede artık olmayan sohbette (çıkarıldığımız grup) `None`; bu, eşitlemeyi durdurmaz.
    fn is_direct(&self, session: &Session, conversation: &str) -> Result<Option<bool>> {
        if session.machine.is_direct(conversation.to_owned()) {
            return Ok(Some(true));
        }
        match self.conversation(session, conversation) {
            Ok(c) => Ok(Some(c.is_direct())),
            Err(Error::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn open(&self, session: &Session, row: &Pending) -> Result<mimir_crypto::OpenedItem> {
        self.open_item(session, &row.sender_id, &row.conversation_id, Some(row.id.clone()), &row.content)
    }

    pub(crate) fn open_item(
        &self,
        session: &Session,
        sender: &str,
        conversation: &str,
        id: Option<String>,
        content: &str,
    ) -> Result<mimir_crypto::OpenedItem> {
        let attempt = || {
            session.machine.open(sender.to_owned(), Some(conversation.to_owned()), id.clone(), content.to_owned())
        };
        let mut outcome = attempt();
        // Rehberimiz eski olabilir: karşı taraf yeni cihaz eklemiş ya da onu onaylamıştır.
        if matches!(outcome, Err(CryptoError::UnknownDevice)) {
            match self.refresh_directory(session, sender, true) {
                // Arkadaşlık ya da ortak sohbet bitmiş: mesaj kuyrukta bekler, ötekileri durdurmaz.
                Err(Error::Refused(404, _)) => return Err(Error::NeedsApproval),
                other => other?,
            };
            outcome = attempt();
        } else if matches!(outcome, Err(CryptoError::UntrustedDevice)) {
            self.refresh_directory(session, sender, false)?;
            outcome = attempt();
        }
        match outcome {
            Err(CryptoError::UntrustedDevice) => Err(Error::NeedsApproval),
            other => Ok(other?),
        }
    }

    // ───────────── Gönderme ─────────────

    pub fn send(&self, conversation: &str, text: &str) -> Result<String> {
        let text = checked(text)?;
        let _guard = self.lock();
        let session = self.session()?;
        let id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        let mut row = Row {
            id: id.clone(),
            conversation: conversation.to_owned(),
            created_at_ms: now,
            unread: false,
            data: Stored {
                sender: session.me.id.clone(),
                body: text_body(text.to_owned()),
                status: "sending".into(),
                edited: false,
                written_at_ms: now,
            },
        };
        self.store.save(&row)?;
        self.deliver(&session, &mut row)?;
        Ok(id)
    }

    /// Gönderilememiş mesajı aynı kimlikle yeniden dener; sunucuya ulaşmışsa ikinci kez yazılmaz.
    pub fn retry(&self, id: &str) -> Result<()> {
        if self.store.find(id)?.is_some_and(|row| photo::note(&row).is_some()) {
            return self.send_photo(id);
        }
        let _guard = self.lock();
        let session = self.session()?;
        let mut row = self.store.find(id)?.ok_or(Error::NotFound)?;
        if row.data.sender != session.me.id || !matches!(row.data.status.as_str(), "failed" | "sending") {
            return Ok(());
        }
        self.deliver(&session, &mut row)
    }

    pub(crate) fn deliver(&self, session: &Session, row: &mut Row) -> Result<()> {
        let item = Item {
            kind: ItemKind::Message,
            conversation_id: row.conversation.clone(),
            id: row.id.clone(),
            body: row.data.body.clone(),
            sent_at_ms: row.data.written_at_ms,
        };
        let outcome = self.post_sealed(session, item, |content| {
            let path = format!("api/messages/{}", row.conversation);
            self.api.call::<Value>("POST", &path, Some(json!({ "content": content, "id": row.id })))
        });
        match outcome {
            Ok(reply) => {
                row.data.status = "sent".into();
                if let Some(at) = reply["createdAt"].as_str().map(parse_ms).filter(|t| *t > 0) {
                    row.created_at_ms = at;
                }
                self.store.save(row)
            }
            Err(e) => {
                row.data.status = "failed".into();
                self.store.save(row)?;
                Err(e)
            }
        }
    }

    fn post_sealed<T>(&self, session: &Session, item: Item, post: impl Fn(&str) -> Result<T>) -> Result<T> {
        let conversation = item.conversation_id.clone();
        if !session.groups.is_encrypted(conversation.clone()) {
            let outcome = self.seal(session, item.clone()).and_then(|content| post(&content));
            let switched = matches!(&outcome, Err(Error::Refused(400, code)) if code == "encryption_required");
            if !switched || session.machine.is_direct(conversation.clone()) {
                return outcome;
            }
            // Grup biz öğrenmeden şifreliye çevrilmiş.
            self.sync_all(session)?;
            if !session.groups.is_encrypted(conversation) {
                return outcome;
            }
        }
        self.post_to_group(session, &item, post)
    }

    fn seal(&self, session: &Session, item: Item) -> Result<String> {
        let machine = &session.machine;
        let info = self.conversation(session, &item.conversation_id)?;
        if !info.is_direct() && !machine.is_direct(item.conversation_id.clone()) {
            return Ok(item.body);
        }
        let peer = info.other_user_id.ok_or(Error::NotFound)?;
        self.refresh_directory(session, &session.me.id, false)?;
        match self.refresh_directory(session, &peer, false)? {
            PeerTrust::NoDevices => return Err(Error::NoDevices),
            PeerTrust::IdentityChanged => return Err(Error::NeedsApproval),
            PeerTrust::Trusted | PeerTrust::NewDevice => {}
        }
        self.open_missing(session, &peer)?;
        self.open_missing(session, &session.me.id)?;
        let sealed = machine.seal(peer, item, None)?;
        self.persist(machine)?;
        Ok(sealed)
    }

    pub(crate) fn open_missing(&self, session: &Session, user: &str) -> Result<()> {
        let missing = session.machine.missing_sessions(user.to_owned());
        if missing.is_empty() {
            return Ok(());
        }
        for device in self.fetch_devices(user)?.iter().filter(|d| missing.contains(&d.curve25519)) {
            let path = format!("api/keys/users/{user}/claim?deviceId={}", device.device_id);
            let claimed: Vec<ClaimedDevice> = self.api.call("POST", &path, None)?;
            for c in claimed {
                let Some(key) = c.one_time_key else { continue };
                let claimed = ClaimedKey { curve25519: c.curve25519, key: key.key, signature: key.signature };
                session.machine.open_session(user.to_owned(), claimed)?;
            }
        }
        self.persist(&session.machine)
    }

    pub fn edit(&self, id: &str, text: &str) -> Result<()> {
        let text = &text_body(checked(text)?.to_owned());
        let _guard = self.lock();
        let session = self.session()?;
        let mut row = self.store.find(id)?.ok_or(Error::NotFound)?;
        if row.data.sender != session.me.id || row.data.status != "sent" || photo::note(&row).is_some() {
            return Err(Error::NotFound);
        }
        // Saat geri alınmış olsa bile düzenleme öncekinden yeni sayılmalı.
        let at = now_ms().max(row.data.written_at_ms + 1);
        let item = Item {
            kind: ItemKind::Edit,
            conversation_id: row.conversation.clone(),
            id: id.to_owned(),
            body: text.to_owned(),
            sent_at_ms: at,
        };
        self.post_sealed(&session, item, |content| {
            let body = json!({ "content": content, "conversationId": row.conversation });
            self.api.send("PATCH", &format!("api/messages/{id}"), Some(body))
        })?;
        row.data.body = text.to_owned();
        row.data.edited = true;
        row.data.written_at_ms = at;
        self.store.save(&row)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let _guard = self.lock();
        let session = self.session()?;
        let row = self.store.find(id)?.ok_or(Error::NotFound)?;
        if row.data.sender == session.me.id && row.data.status == "sent" {
            let path = format!("api/messages/{id}?conversationId={}", row.conversation);
            match self.api.send("DELETE", &path, None) {
                Ok(_) | Err(Error::Refused(404, _)) => {}
                Err(e) => return Err(e),
            }
        }
        self.store.delete(id)
    }

    // ───────────── Arkadaşlar ─────────────

    pub fn friends(&self) -> Result<Vec<Friend>> {
        self.api.call("GET", "api/friends", None)
    }

    pub fn remove_friend(&self, user: &str) -> Result<()> {
        self.api.send("DELETE", &format!("api/friends/{user}"), None).map(|_| ())
    }

    /// Sunucu parola değişince bütün oturumları kapatır; bu cihaz yeni parolayla hemen yeniden girer.
    pub fn change_password(&self, current: &str, new: &str) -> Result<()> {
        let username = self.session()?.me.username.clone();
        self.api.send("POST", "api/auth/change-password", Some(json!({ "currentPassword": current, "newPassword": new })))?;
        self.api.login(&username, new)?;
        // Yeni oturum da bu cihaza bağlanmalı; yoksa cihaz kaldırılınca açık kalırdı.
        // Parola değişti: burada kopan ağ başarısızlık sayılmaz, sonraki bağlanış yeniden dener.
        let _ = self.start();
        Ok(())
    }

    /// `refresh` yokken yalnızca saklananlar döner; ekran bağlantıyı beklemeden dolar.
    pub fn avatars(&self, refresh: bool) -> Result<Vec<Avatar>> {
        if refresh {
            self.refresh_avatars()?;
        }
        Ok(self.kept_avatars().into_iter().filter(|k| !k.seen.jpeg.is_empty()).map(|k| k.seen).collect())
    }

    /// Okunamayan önbellek yok sayılır; anahtarlar yeniden istenir.
    fn kept_avatars(&self) -> Vec<KeptAvatar> {
        self.store.get(AVATARS).ok().flatten().unwrap_or_default()
    }

    fn refresh_avatars(&self) -> Result<()> {
        let wanted = self.open_avatar_keys()?;
        for (user, note) in wanted {
            let id = note.id.clone();
            // Listeyle indirme arasında değişmiş ya da silinmiş olabilir; sonraki tazelemede yeniden bakılır.
            let Some(photo) = self.download_avatar(&user, note)? else { continue };
            let _guard = self.lock();
            // Bu sırada çıkış yapıldıysa silinen depoya yeniden yazılmaz.
            self.session()?;
            let mut kept = self.kept_avatars();
            if let Some(k) = kept.iter_mut().find(|k| k.seen.user_id == user && k.seen.version == id) {
                k.seen.jpeg = BASE64.encode(photo);
                self.store.put(AVATARS, &kept)?;
            }
        }
        self.share_avatar()
    }

    /// Listeyi alır, yeni gelen anahtarları açıp saklar; indirilecek fotoğrafları döner.
    fn open_avatar_keys(&self) -> Result<Vec<(String, PhotoNote)>> {
        let _guard = self.lock();
        let session = self.session()?;
        let mut known = self.kept_avatars();
        let listed: Vec<ListedAvatar> = self.api.call("GET", "api/avatars", None)?;
        let (mut kept, mut wanted, mut unusable) = (Vec::new(), Vec::new(), Vec::new());
        for a in listed {
            let mut entry = match known.iter().position(|k| k.seen.user_id == a.user_id && k.seen.version == a.version) {
                Some(at) => known.swap_remove(at),
                None => KeptAvatar {
                    seen: Avatar { user_id: a.user_id.clone(), username: a.username.clone(), version: a.version.clone(), jpeg: String::new() },
                    note: None,
                },
            };
            entry.seen.username = a.username;
            if let (None, Some(key)) = (&entry.note, a.key) {
                match self.open_item(&session, &a.user_id, AVATAR_CONTEXT, Some(a.version.clone()), &key) {
                    Ok(item) if item.kind == ItemKind::Avatar && avatar_note(&item.body, &a.version).is_some() => entry.note = Some(item.body),
                    Ok(_) | Err(Error::Crypto(_)) => unusable.push(a.user_id.clone()),
                    // Cihaz henüz onaylanmadı ya da sunucuya ulaşılamadı: anahtar yerinde bekler.
                    Err(_) => {}
                }
            }
            if entry.seen.jpeg.is_empty() {
                if let Some(note) = entry.note.as_deref().and_then(|n| avatar_note(n, &a.version)) {
                    wanted.push((a.user_id, note));
                }
            }
            kept.push(entry);
        }
        // Anahtar bir kez açılır; açılmış hâli oturumdan önce saklanmazsa kaybolurdu.
        self.store.put(AVATARS, &kept)?;
        self.persist(&session.machine)?;
        for user in unusable {
            let _ = self.api.send("DELETE", &format!("api/avatars/{user}/key"), None);
        }
        Ok(wanted)
    }

    fn download_avatar(&self, user: &str, note: PhotoNote) -> Result<Option<Vec<u8>>> {
        let sealed: AvatarData = match self.api.call("GET", &format!("api/avatars/{user}"), None) {
            Ok(sealed) => sealed,
            Err(Error::Refused(404, _)) => return Ok(None),
            Err(e) => return Err(e),
        };
        if sealed.version != note.id {
            return Ok(None);
        }
        Ok(BASE64.decode(sealed.data).ok().and_then(|data| open_photo(note, data).ok()))
    }

    /// Fotoğrafın anahtarını, onu henüz almamış arkadaş cihazlarına ve kendi öbür cihazlarımıza mühürler.
    fn share_avatar(&self) -> Result<()> {
        let me = self.session()?.me.id.clone();
        let Some(own) = self.kept_avatars().into_iter().find(|k| k.seen.user_id == me) else { return Ok(()) };
        let Some(note) = own.note else { return Ok(()) };
        let missing: MissingAvatarKeys = self.api.call("GET", "api/avatars/me/missing", None)?;
        if missing.version.as_deref() != Some(own.seen.version.as_str()) {
            return Ok(());
        }
        let mut by_user: HashMap<String, Vec<MissingDevice>> = HashMap::new();
        for d in missing.devices {
            by_user.entry(d.user_id.clone()).or_default().push(d);
        }
        for (user, devices) in by_user {
            let keys = match self.seal_avatar(&user, &devices, &own.seen.version, &note) {
                Ok(keys) => keys,
                // Sunucu yavaşlatıyorsa kalanlar sonraki tazelemede gider.
                Err(Error::Refused(429, _)) => return Ok(()),
                Err(e @ (Error::Network | Error::SignedOut | Error::DeviceRemoved)) => return Err(e),
                Err(_) => continue,
            };
            if !keys.is_empty() {
                let body = json!({ "version": own.seen.version, "keys": keys });
                match self.api.send("PUT", "api/avatars/me/keys", Some(body)) {
                    Err(Error::Refused(409, _)) => return Ok(()),
                    other => other?,
                };
            }
        }
        Ok(())
    }

    fn seal_avatar(&self, user: &str, devices: &[MissingDevice], version: &str, note: &str) -> Result<Vec<Value>> {
        let _guard = self.lock();
        let session = self.session()?;
        let machine = &session.machine;
        if matches!(self.refresh_directory(&session, user, false)?, PeerTrust::NoDevices | PeerTrust::IdentityChanged) && user != session.me.id {
            return Ok(Vec::new());
        }
        let known = machine.devices_of(user.to_owned());
        let ready: Vec<_> = devices.iter().filter(|d| known.iter().any(|k| k.curve25519 == d.curve25519 && k.trusted && k.active)).collect();
        if ready.is_empty() {
            return Ok(Vec::new());
        }
        self.open_missing(&session, user)?;
        let mut keys = Vec::new();
        for d in ready {
            let item = Item {
                kind: ItemKind::Avatar,
                conversation_id: AVATAR_CONTEXT.into(),
                id: version.to_owned(),
                body: note.to_owned(),
                sent_at_ms: now_ms(),
            };
            if let Ok(content) = machine.seal(user.to_owned(), item, Some(d.curve25519.clone())) {
                keys.push(json!({ "deviceId": d.device_id, "content": content }));
            }
        }
        self.persist(machine)?;
        Ok(keys)
    }

    pub fn set_avatar(&self, jpeg: &str) -> Result<()> {
        let mut photo = seal_photo(BASE64.decode(jpeg).map_err(|_| CryptoError::InvalidPhoto)?)?;
        photo.note.id = uuid::Uuid::new_v4().to_string();
        if !avatar_fits(&photo.note) {
            return Err(CryptoError::InvalidPhoto.into());
        }
        let version = photo.note.id.clone();
        {
            let _guard = self.lock();
            let me = self.session()?.me.clone();
            let mut kept = self.kept_avatars();
            kept.retain(|k| k.seen.user_id != me.id);
            kept.push(KeptAvatar {
                seen: Avatar { user_id: me.id, username: me.username, version: version.clone(), jpeg: BASE64.encode(&photo.photo) },
                note: Some(photo_body(photo.note)?),
            });
            self.api.send("PUT", "api/avatars/me", Some(json!({ "version": version, "data": BASE64.encode(photo.data) })))?;
            self.store.put(AVATARS, &kept)?;
        }
        // Fotoğraf kondu; anahtarı şimdi gitmeyen cihaza sonraki tazelemede gider.
        let _ = self.share_avatar();
        Ok(())
    }

    pub fn remove_avatar(&self) -> Result<()> {
        self.api.send("DELETE", "api/avatars/me", None).map(|_| ())
    }

    /// Telefonun bildirim adresini bu hesaba bağlar.
    pub fn register_push(&self, token: &str, platform: &str) -> Result<()> {
        self.api.send("POST", "api/me/devices", Some(json!({ "fcmToken": token, "platform": platform }))).map(|_| ())
    }

    pub fn unregister_push(&self, token: &str) -> Result<()> {
        self.api.send("DELETE", &format!("api/me/devices/{token}"), None).map(|_| ())
    }

    pub fn friend_requests(&self) -> Result<Vec<FriendRequest>> {
        self.api.call("GET", "api/friends/requests/pending", None)
    }

    pub fn accept_friend(&self, request: &str) -> Result<()> {
        self.api.send("POST", &format!("api/friends/requests/{request}/accept"), None).map(|_| ())
    }

    pub fn reject_friend(&self, request: &str) -> Result<()> {
        self.api.send("POST", &format!("api/friends/requests/{request}/reject"), None).map(|_| ())
    }

    /// `face_to_face`: ekrandan okutulan, beş dakikalık QR; değilse bir gün geçerli bağlantı.
    pub fn create_friend_code(&self, face_to_face: bool) -> Result<FriendCode> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Created {
            url: String,
            expires_at: String,
        }
        let kind = if face_to_face { "Qr" } else { "Link" };
        let made: Created = self.api.call("POST", "api/friends/codes", Some(json!({ "kind": kind })))?;
        let qr = if face_to_face { qr_rows(&made.url)? } else { Vec::new() };
        Ok(FriendCode { url: made.url, expires_at_ms: parse_ms(&made.expires_at), qr })
    }

    /// Eski anahtar o anda geçersizleşir.
    pub fn regenerate_friend_key(&self) -> Result<String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Fresh {
            friend_key: String,
        }
        let fresh: Fresh = self.api.call("POST", "api/me/regenerate-friend-key", None)?;
        self.keep_friend_key(Some(&fresh.friend_key))?;
        Ok(fresh.friend_key)
    }

    /// Anahtar ve ayarlar hesaba aittir; öbür cihazda değişmiş olabileceği için sunucudan okunur.
    pub fn profile(&self) -> Result<Profile> {
        let profile: Profile = self.api.call("GET", "api/me", None)?;
        self.keep_friend_key(profile.friend_key.as_deref())?;
        Ok(profile)
    }

    fn keep_friend_key(&self, key: Option<&str>) -> Result<()> {
        let _guard = self.lock();
        // Bu sırada çıkış yapıldıysa silinen depoya yeniden yazılmaz.
        let mut me = self.account().ok_or(Error::SignedOut)?;
        me.friend_key = key.map(str::to_owned);
        self.store.put(ME, &me)
    }

    /// Verilmeyen ayar olduğu gibi kalır.
    pub fn set_privacy(&self, last_seen: Option<bool>, receipts: Option<bool>) -> Result<()> {
        let body = json!({ "shareLastSeen": last_seen, "shareReadReceipts": receipts });
        self.api.send("PATCH", "api/me/privacy", Some(body)).map(|_| ())
    }

    /// Ağı beklemez; haber açık bağlantıdan gider, bağlantı yoksa hiç gitmez.
    pub fn typing(&self, conversation: &str, typing: bool) {
        self.typing.lock().unwrap().insert(conversation.to_owned(), typing);
    }

    pub(crate) fn outgoing(&self) -> Vec<(&'static str, Value)> {
        let waiting = std::mem::take(&mut *self.typing.lock().unwrap());
        waiting.into_iter().map(|(conversation, on)| ("Typing", json!([conversation, on]))).collect()
    }

    /// Davet bağlantısı, davet kodu ya da arkadaşlık anahtarı kabul eder.
    pub fn add_friend(&self, input: &str) -> Result<()> {
        let input = input.trim();
        let code = input.rsplit('/').next().unwrap_or(input);
        if code.len() >= 20 {
            self.api.send("POST", "api/friends/codes/redeem", Some(json!({ "code": code }))).map(|_| ())
        } else {
            self.api.send("POST", "api/friends/requests", Some(json!({ "friendKey": code }))).map(|_| ())
        }
    }

    // ───────────── Yönetim ─────────────

    pub fn pending_users(&self) -> Result<Vec<PendingUser>> {
        self.api.call("GET", "api/admin/users/pending", None)
    }

    pub fn decide_user(&self, user: &str, approve: bool) -> Result<()> {
        let decision = if approve { "approve" } else { "reject" };
        self.api.send("POST", &format!("api/admin/users/{user}/approve"), Some(json!({ "decision": decision }))).map(|_| ())
    }

    pub fn invitations(&self) -> Result<Vec<Invitation>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Row {
            id: String,
            note: Option<String>,
            expires_at: String,
            redeemed_by_username: Option<String>,
            status: String,
        }
        let rows: Vec<Row> = self.api.call("GET", "api/admin/invitations", None)?;
        Ok(rows
            .into_iter()
            .map(|r| Invitation {
                id: r.id,
                note: r.note,
                expires_at_ms: parse_ms(&r.expires_at),
                redeemed_by: r.redeemed_by_username,
                status: r.status,
            })
            .collect())
    }

    /// Davet kodu yalnızca bu yanıtta gelir; sunucu özetini saklar.
    pub fn create_invitation(&self, note: &str, days: u32) -> Result<NewInvitation> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Created {
            token: String,
            expires_at: String,
        }
        let body = json!({ "note": note.trim(), "expiryDays": days });
        let created: Created = self.api.call("POST", "api/admin/invitations", Some(body))?;
        Ok(NewInvitation { token: created.token, expires_at_ms: parse_ms(&created.expires_at) })
    }

    pub fn revoke_invitation(&self, id: &str) -> Result<()> {
        self.api.send("DELETE", &format!("api/admin/invitations/{id}"), None).map(|_| ())
    }

    /// Sunucu izleme panosunun adresi. Yalnızca iç ağ adresi kabul edilir: ele geçirilmiş
    /// bir sunucu yöneticiye dışarıdaki sahte bir giriş sayfasını açtıramasın.
    pub fn monitor_url(&self) -> Result<Option<String>> {
        #[derive(Deserialize)]
        struct Reply {
            url: Option<String>,
        }
        let reply: Reply = self.api.call("GET", "api/admin/monitor", None)?;
        Ok(reply.url.filter(|u| is_internal_url(u)))
    }

    // ───────────── Güvenlik ─────────────

    pub fn security(&self, user: &str) -> Result<SecurityView> {
        let _guard = self.lock();
        let session = self.session()?;
        let listed = self.fetch_devices(user)?;
        let trust = self.apply_directory(&session, user, &listed)?;
        let known = session.machine.devices_of(user.to_owned());
        let own = session.machine.identity_keys().curve25519;
        let mine = user == session.me.id;
        if !mine {
            // Kod iki tarafın bütün cihazlarını kapsar; kendi listemiz de güncel olmalı.
            self.refresh_directory(&session, &session.me.id, true)?;
        }
        Ok(SecurityView {
            trust: match trust {
                PeerTrust::NoDevices => "none",
                PeerTrust::Trusted => "trusted",
                PeerTrust::NewDevice => "newDevice",
                PeerTrust::IdentityChanged => "changed",
            },
            safety_number: if mine { None } else { session.machine.safety_number(user.to_owned()) },
            devices: listed
                .into_iter()
                .filter_map(|d| {
                    let this_device = d.curve25519 == own;
                    let entry = known.iter().find(|k| k.active && k.curve25519 == d.curve25519);
                    if entry.is_none() && !this_device {
                        return None;
                    }
                    Some(DeviceView {
                        trusted: this_device || entry.is_some_and(|k| k.trusted),
                        this_device,
                        code: if mine && !this_device { session.machine.own_device_code(d.curve25519.clone()) } else { None },
                        device_id: d.device_id,
                        curve25519: d.curve25519,
                        label: d.label,
                    })
                })
                .collect(),
        })
    }

    /// Kullanıcının ekranda gördüğü cihazlara güvenir; o sırada eklenen başka biri kapsanmaz.
    pub fn trust_devices(&self, user: &str, curves: &[String]) -> Result<()> {
        let _guard = self.lock();
        let session = self.session()?;
        for curve in curves {
            session.machine.trust_device(user.to_owned(), curve.clone())?;
        }
        session.flow.recheck();
        self.persist(&session.machine)
    }

    pub fn approve_own_device(&self, device_id: &str, curve: &str) -> Result<()> {
        let _guard = self.lock();
        let session = self.session()?;
        let signature = session.machine.approve_own_device(curve.to_owned())?;
        self.persist(&session.machine)?;
        let ed25519 = session.machine.identity_keys().ed25519;
        let body = json!({ "ed25519": ed25519, "signature": signature });
        self.api.send("POST", &format!("api/keys/devices/{device_id}/approval"), Some(body))?;
        self.add_own_devices(&session);
        Ok(())
    }

    pub fn remove_own_device(&self, device_id: &str) -> Result<()> {
        let _guard = self.lock();
        let session = self.session()?;
        self.api.send("DELETE", &format!("api/keys/devices/{device_id}"), None)?;
        self.refresh_directory(&session, &session.me.id, true)?;
        // Kaldırılan cihaz gruplardan hemen çıkar; anahtar bir sonraki mesajı beklemeden yenilenir.
        self.add_own_devices(&session);
        Ok(())
    }

    pub(crate) fn refresh_own_devices(&self) -> Result<()> {
        let _guard = self.lock();
        let session = self.session()?;
        self.refresh_directory(&session, &session.me.id, true)?;
        session.flow.recheck();
        Ok(())
    }

    /// Hesapta bu cihazın onaylamadığı bir cihaz var mı; ağ gerektirmez.
    pub fn own_devices_waiting(&self) -> Result<bool> {
        let session = self.session()?;
        let own = session.machine.identity_keys().curve25519;
        let known = session.machine.devices_of(session.me.id.clone());
        Ok(known.iter().any(|d| d.active && !d.trusted && d.curve25519 != own))
    }

    pub fn device_removed(&self) -> Result<bool> {
        self.api.device_removed()
    }
}

fn checked(text: &str) -> Result<&str> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::NotFound);
    }
    if text.chars().count() > MAX_TEXT {
        return Err(Error::TooLong);
    }
    Ok(text)
}

fn qr_rows(text: &str) -> Result<Vec<String>> {
    let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium)
        .map_err(|_| Error::Refused(200, "unexpected_reply".into()))?;
    let side = 0..qr.size();
    Ok(side.clone().map(|y| side.clone().map(|x| if qr.get_module(x, y) { '1' } else { '0' }).collect()).collect())
}

fn key_json(key: &SignedOneTimeKey) -> Value {
    json!({ "keyId": key.key_id, "key": key.key, "signature": key.signature })
}

// Bilgisayarın adı değil işletim sistemi: ad çoğu zaman sahibinin adını taşır.
fn device_label() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows bilgisayar",
        "ios" => "iPhone",
        "linux" => "Linux bilgisayar",
        _ => "Bilgisayar",
    }
}

fn is_internal_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://")) else { return false };
    let authority = rest.split('/').next().unwrap_or_default();
    let host = authority.split_once(':').map_or(Some(authority), |(host, port)| port.parse::<u16>().ok().map(|_| host));
    url.chars().all(|c| c.is_ascii_graphic())
        && host.and_then(|h| h.parse::<std::net::Ipv4Addr>().ok()).is_some_and(|ip| ip.is_private())
}

#[cfg(test)]
mod tests {
    use super::is_internal_url;

    #[test]
    fn izleme_adresi_yalnizca_ic_agda() {
        for url in ["http://10.0.0.60:3000", "https://192.168.1.5/d/sunucu", "http://172.16.0.1"] {
            assert!(is_internal_url(url), "{url}");
        }
        for url in [
            "", "10.0.0.60", "file:///etc/passwd", "javascript:alert(1)", "http://8.8.8.8", "https://ornek.com",
            "http://10.0.0.60@ornek.com", "http://10.0.0.60.ornek.com", "http://10.0.0.60\\@ornek.com/",
            "http://10.0.0.60:x", "http://10.0.0.60 ornek", "http://10.0.0.60?@ornek.com", "http://127.0.0.1",
        ] {
            assert!(!is_internal_url(url), "{url}");
        }
    }
}
