//! Birebir mesaj ve arama sinyalinin güven kuralları ile zarf biçimi (ADR-024).
//!
//! Hangi cihaza şifreleneceği ve gelen zarfın kabul edilip edilmeyeceği burada
//! kararlaştırılır; istemciler yalnızca ağ ve saklama işini yapar.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};

use crate::machine::{push_session, State};
use crate::{verify_signature, CryptoError, CryptoMachine, Envelope};

const WIRE_PREFIX: &str = "mimir-e2ee:2:";

/// Rehberin döndürdüğü cihaz. Sunucudan gelir, doğrulanana kadar güvenilmez.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DirectoryDevice {
    pub curve25519: String,
    pub ed25519: String,
    /// `mimir-device:{kullanıcı}:{curve25519}` metninin imzası.
    pub signature: String,
    pub approved_by: Option<ApprovedBy>,
}

/// Aynı hesabın başka bir cihazının bu cihaza verdiği onay.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ApprovedBy {
    pub ed25519: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct KnownDevice {
    pub curve25519: String,
    pub ed25519: String,
    pub trusted: bool,
    /// Rehberin son yanıtında var mıydı?
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PeerTrust {
    /// Rehberde doğrulanabilen cihazı yok.
    NoDevices,
    Trusted,
    /// Güvenilen cihazların yanında onay bekleyen yeni cihaz var.
    NewDevice,
    /// Güvenilen hiçbir cihaz kalmamış; onaylanana kadar gönderilemez.
    IdentityChanged,
}

/// Rehberden bir cihaz için alınan tek kullanımlık (ya da yedek) anahtar.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ClaimedKey {
    pub curve25519: String,
    pub key: String,
    pub signature: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Message,
    Edit,
    CallOffer,
    CallAnswer,
    CallIce,
    /// Profil fotoğrafının anahtarı.
    Avatar,
}

impl ItemKind {
    fn is_call(self) -> bool {
        matches!(self, Self::CallOffer | Self::CallAnswer | Self::CallIce)
    }
}

/// Şifrelenecek içerik. `id` mesaj ya da arama kimliğidir ve zarfın içine yazılır.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Item {
    pub kind: ItemKind,
    pub conversation_id: String,
    pub id: String,
    pub body: String,
    pub sent_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct OpenedItem {
    pub kind: ItemKind,
    pub conversation_id: String,
    pub id: String,
    pub body: String,
    pub sent_at_ms: i64,
    pub sender_device: String,
}

/// Olm zarfının içindeki metin. Gönderen, alıcı ve sohbet burada da yazar: sunucunun
/// zarfı başka bir kişiye, sohbete ya da mesaja iliştirmesi böyle anlaşılır.
#[derive(Serialize, Deserialize)]
struct Payload {
    t: ItemKind,
    f: String,
    o: String,
    c: String,
    i: String,
    d: String,
    ts: i64,
}

#[derive(Serialize, Deserialize)]
struct Wire {
    s: String,
    r: BTreeMap<String, (u8, String)>,
}

pub(crate) fn normalize(id: &str) -> String {
    id.trim().to_ascii_lowercase()
}

pub(crate) fn device_message(user: &str, curve: &str) -> String {
    format!("mimir-device:{user}:{curve}")
}

fn approval_message(user: &str, curve: &str, ed: &str) -> String {
    format!("mimir-approve:{user}:{curve}:{ed}")
}

#[uniffi::export]
pub fn is_sealed(content: &str) -> bool {
    content.starts_with("mimir-e2ee:")
}

#[uniffi::export]
impl CryptoMachine {
    /// Rehber yanıtını işler; imzası tutmayan cihaz yok sayılır. İlk görülen kişinin cihazları
    /// sabitlenir. Kendi hesabımızdaki her cihaz ve sonradan çıkanlar, güvenilen bir cihazın
    /// onayı yoksa kullanıcı kabul edene kadar bekler.
    pub fn update_directory(&self, user_id: String, devices: Vec<DirectoryDevice>) -> PeerTrust {
        let user = normalize(&user_id);
        let mut state = self.lock();
        let own = user == state.user_id;
        let own_curve = state.device.identity_keys().curve25519;
        let valid: Vec<_> = devices
            .into_iter()
            .filter(|d| d.curve25519 != own_curve)
            .filter(|d| {
                verify_signature(&d.ed25519, &device_message(&user, &d.curve25519), &d.signature)
                    .is_ok()
            })
            .collect();

        let first_contact = !state.peers.contains_key(&user);
        // Kendi hesabımızda boş liste de kaydedilir: ilk cihazdan sonra gelenler onay beklesin.
        if first_contact && valid.is_empty() && !own {
            return PeerTrust::NoDevices;
        }
        let known = state.peers.entry(user.clone()).or_default();
        known.iter_mut().for_each(|k| k.active = false);
        for d in &valid {
            match known.iter_mut().find(|k| k.curve25519 == d.curve25519) {
                Some(k) => k.active = k.ed25519 == d.ed25519,
                None => known.push(KnownDevice {
                    curve25519: d.curve25519.clone(),
                    ed25519: d.ed25519.clone(),
                    // Kendi cihazlarımızı tanırız: sunucunun ilk girişte eklediği biri kopya alamasın.
                    trusted: first_contact && !own,
                    active: true,
                }),
            }
        }
        while let Some(index) = known.iter().position(|k| {
            k.active && !k.trusted && valid.iter().any(|d| is_approved(&user, k, d, known))
        }) {
            known[index].trusted = true;
        }
        trust_of(known)
    }

    pub fn devices_of(&self, user_id: String) -> Vec<KnownDevice> {
        self.lock().peers.get(&normalize(&user_id)).cloned().unwrap_or_default()
    }

    pub fn trust(&self, user_id: String) -> PeerTrust {
        self.lock().peers.get(&normalize(&user_id)).map_or(PeerTrust::NoDevices, |k| trust_of(k))
    }

    /// Kullanıcının açık kararıyla bir cihaza güvenir.
    pub fn trust_device(&self, user_id: String, curve25519: String) -> Result<(), CryptoError> {
        let mut state = self.lock();
        state
            .peers
            .get_mut(&normalize(&user_id))
            .and_then(|list| list.iter_mut().find(|k| k.curve25519 == curve25519))
            .map(|k| k.trusted = true)
            .ok_or(CryptoError::UnknownDevice)
    }

    /// Kendi hesabımızdaki yeni cihazı onaylar; dönen imza rehbere yüklenince
    /// bu cihaza güvenen herkes yenisine de güvenir.
    pub fn approve_own_device(&self, curve25519: String) -> Result<String, CryptoError> {
        let mut state = self.lock();
        let user = state.user_id.clone();
        let device = state
            .peers
            .get_mut(&user)
            .and_then(|list| list.iter_mut().find(|k| k.curve25519 == curve25519))
            .ok_or(CryptoError::UnknownDevice)?;
        device.trusted = true;
        let message = approval_message(&user, &device.curve25519, &device.ed25519);
        Ok(state.device.sign(&message))
    }

    /// Bu cihaz ile hesabımızdaki başka bir cihazın ekranında aynı çıkması gereken kod.
    /// Yalnızca ikisinin anahtarına bağlıdır; bekleyen üçüncü bir cihaz sonucu değiştirmez.
    pub fn own_device_code(&self, curve25519: String) -> Option<String> {
        let state = self.lock();
        let other = state
            .peers
            .get(&state.user_id)?
            .iter()
            .find(|k| k.active && k.curve25519 == curve25519)?;
        let own = state.device.identity_keys();
        let mut pair = [
            (own.curve25519, own.ed25519),
            (other.curve25519.clone(), other.ed25519.clone()),
        ];
        pair.sort();
        digits(&("mimir-own-device:1", &state.user_id, &pair))
    }

    /// İki tarafın ekranında aynı çıkması gereken 60 haneli güvenlik kodu. Karşı tarafın
    /// bekleyen cihazları da katılır, bizimkiler ancak onaylanınca: ikimize birden
    /// gösterilen sahte bir cihaz kodları farklı çıkarır.
    pub fn safety_number(&self, peer_user_id: String) -> Option<String> {
        let state = self.lock();
        let peer = normalize(&peer_user_id);
        let theirs = active_keys(state.peers.get(&peer)?, false);
        if theirs.is_empty() {
            return None;
        }
        let mut mine = state
            .peers
            .get(&state.user_id)
            .map(|k| active_keys(k, true))
            .unwrap_or_default();
        let own = state.device.identity_keys();
        mine.push((own.curve25519, own.ed25519));
        mine.sort();

        let mut sides = [(state.user_id.clone(), mine), (peer, theirs)];
        sides.sort();
        digits(&("mimir-safety:1", &sides))
    }

    /// Göndermeden önce oturum açılması gereken güvenilir cihazlar.
    pub fn missing_sessions(&self, user_id: String) -> Vec<String> {
        let state = self.lock();
        state
            .recipients(&normalize(&user_id))
            .into_iter()
            .filter(|c| state.sessions.get(c).is_none_or(|list| list.is_empty()))
            .collect()
    }

    /// Rehberden alınan anahtarla oturum açar. İmza, yanıttaki değil daha önce
    /// sabitlenmiş Ed25519 anahtarıyla doğrulanır.
    pub fn open_session(&self, user_id: String, claimed: ClaimedKey) -> Result<(), CryptoError> {
        let mut state = self.lock();
        let known = state
            .peers
            .get(&normalize(&user_id))
            .and_then(|list| list.iter().find(|k| k.curve25519 == claimed.curve25519))
            .ok_or(CryptoError::UnknownDevice)?;
        if !known.trusted {
            return Err(CryptoError::UntrustedDevice);
        }
        let session = state.device.start_session(
            &known.curve25519,
            &known.ed25519,
            &claimed.key,
            &claimed.signature,
        )?;
        push_session(&mut state.sessions, claimed.curve25519, session);
        Ok(())
    }

    /// İçeriği karşı tarafın güvenilen bütün cihazlarına (mesajlarda kendi öteki
    /// cihazlarımıza da) şifreler. `only_device` verilirse yalnızca ona.
    pub fn seal(
        &self,
        peer_user_id: String,
        item: Item,
        only_device: Option<String>,
    ) -> Result<String, CryptoError> {
        let peer = normalize(&peer_user_id);
        let mut state = self.lock();
        let conversation = normalize(&item.conversation_id);
        let is_text = matches!(item.kind, ItemKind::Message | ItemKind::Edit);
        if is_text {
            state.pin_direct(&conversation, &peer)?;
        } else if item.kind.is_call() {
            state.check_direct(&conversation, &peer)?;
        }

        let mut theirs = state.recipients(&peer);
        if theirs.is_empty() {
            return Err(match state.peers.get(&peer) {
                Some(list) if list.iter().any(|k| k.active) => CryptoError::UntrustedDevice,
                _ => CryptoError::UnknownDevice,
            });
        }
        if let Some(only) = only_device {
            theirs.retain(|c| *c == only);
        }
        let own = if is_text { state.recipients(&state.user_id) } else { Vec::new() };

        let payload = Payload {
            t: item.kind,
            f: state.user_id.clone(),
            o: peer,
            c: conversation,
            i: normalize(&item.id),
            d: item.body,
            ts: item.sent_at_ms,
        };
        let payload = serde_json::to_string(&payload).map_err(|_| CryptoError::EncryptionFailed)?;

        let mut r = BTreeMap::new();
        for curve in &theirs {
            state.seal_to(curve, &payload, &mut r)?;
        }
        if r.is_empty() {
            return Err(CryptoError::NoSession);
        }
        for curve in &own {
            state.seal_to(curve, &payload, &mut r)?;
        }
        let wire = Wire { s: state.device.identity_keys().curve25519, r };
        let json = serde_json::to_string(&wire).map_err(|_| CryptoError::EncryptionFailed)?;
        Ok(format!("{WIRE_PREFIX}{json}"))
    }

    /// Gelen zarfı çözer. `UntrustedDevice` dönerse zarf tüketilmemiştir; cihaz
    /// onaylanınca yeniden çözülebilir. Verilen sohbet ve kimlik zarfın içindekiyle
    /// karşılaştırılır.
    pub fn open(
        &self,
        sender_user_id: String,
        conversation_id: Option<String>,
        id: Option<String>,
        content: String,
    ) -> Result<OpenedItem, CryptoError> {
        let sender = normalize(&sender_user_id);
        let json = content.strip_prefix(WIRE_PREFIX).ok_or(CryptoError::InvalidMessage)?;
        let mut wire: Wire = serde_json::from_str(json).map_err(|_| CryptoError::InvalidMessage)?;

        let mut state = self.lock();
        let me = state.device.identity_keys().curve25519;
        let (kind, body) = wire.r.remove(&me).ok_or(CryptoError::NotForThisDevice)?;
        let known = state
            .peers
            .get(&sender)
            .and_then(|list| list.iter().find(|k| k.curve25519 == wire.s))
            .ok_or(CryptoError::UnknownDevice)?;
        if !known.trusted {
            return Err(CryptoError::UntrustedDevice);
        }

        let plaintext = state.decrypt(&wire.s, &Envelope { kind, body })?;
        let payload: Payload =
            serde_json::from_str(&plaintext).map_err(|_| CryptoError::InvalidMessage)?;

        let from_me = sender == state.user_id;
        let matches = payload.f == sender
            && (from_me || payload.o == state.user_id)
            && conversation_id.is_none_or(|c| normalize(&c) == payload.c)
            && id.is_none_or(|i| normalize(&i) == payload.i);
        if !matches {
            return Err(CryptoError::ContextMismatch);
        }
        let other = if from_me { &payload.o } else { &payload.f };
        if matches!(payload.t, ItemKind::Message | ItemKind::Edit) {
            state.pin_direct(&payload.c, other)?;
        } else if payload.t.is_call() {
            state.check_direct(&payload.c, other)?;
        }
        Ok(OpenedItem {
            kind: payload.t,
            conversation_id: payload.c,
            id: payload.i,
            body: payload.d,
            sent_at_ms: payload.ts,
            sender_device: wire.s,
        })
    }

    /// Sohbeti birebir olarak sabitler: sunucu sonradan grup gösterse de düz gönderilmez,
    /// karşı taraf da değiştirilemez.
    pub fn remember_direct(
        &self,
        conversation_id: String,
        peer_user_id: String,
    ) -> Result<(), CryptoError> {
        self.lock().pin_direct(&normalize(&conversation_id), &normalize(&peer_user_id))
    }

    pub fn is_direct(&self, conversation_id: String) -> bool {
        self.lock().direct.contains_key(&normalize(&conversation_id))
    }
}

impl State {
    fn recipients(&self, user: &str) -> Vec<String> {
        self.peers
            .get(user)
            .into_iter()
            .flatten()
            .filter(|k| k.active && k.trusted)
            .map(|k| k.curve25519.clone())
            .collect()
    }

    /// Oturumu olmayan cihaz atlanır: tek bir cihazın anahtarı bitti diye mesaj durmasın.
    fn seal_to(
        &mut self,
        curve: &str,
        payload: &str,
        out: &mut BTreeMap<String, (u8, String)>,
    ) -> Result<(), CryptoError> {
        if let Some(session) = self.sessions.get_mut(curve).and_then(|list| list.last_mut()) {
            let envelope = session.encrypt(payload)?;
            out.insert(curve.to_owned(), (envelope.kind, envelope.body));
        }
        Ok(())
    }

    /// Arama sohbeti sabitlemez ama sabitlenmişe uyar: sunucu birebir aramaya üçüncü birini sokamasın.
    fn check_direct(&self, conversation: &str, peer: &str) -> Result<(), CryptoError> {
        match self.direct.get(conversation) {
            Some(known) if known != peer => Err(CryptoError::ContextMismatch),
            _ => Ok(()),
        }
    }

    fn pin_direct(&mut self, conversation: &str, peer: &str) -> Result<(), CryptoError> {
        match self.direct.get(conversation) {
            Some(pinned) if pinned != peer => Err(CryptoError::ContextMismatch),
            Some(_) => Ok(()),
            None => {
                self.direct.insert(conversation.to_owned(), peer.to_owned());
                Ok(())
            }
        }
    }
}

fn is_approved(user: &str, k: &KnownDevice, d: &DirectoryDevice, known: &[KnownDevice]) -> bool {
    let Some(approval) = &d.approved_by else { return false };
    d.curve25519 == k.curve25519
        && known.iter().any(|t| t.trusted && t.active && t.ed25519 == approval.ed25519)
        && verify_signature(
            &approval.ed25519,
            &approval_message(user, &k.curve25519, &k.ed25519),
            &approval.signature,
        )
        .is_ok()
}

fn trust_of(known: &[KnownDevice]) -> PeerTrust {
    let trusted = known.iter().any(|k| k.active && k.trusted);
    let waiting = known.iter().any(|k| k.active && !k.trusted);
    match (trusted, waiting) {
        (true, false) => PeerTrust::Trusted,
        (true, true) => PeerTrust::NewDevice,
        (false, true) => PeerTrust::IdentityChanged,
        (false, false) => PeerTrust::NoDevices,
    }
}

/// 12 öbek hâlinde 60 haneli özet.
fn digits(input: &impl Serialize) -> Option<String> {
    let digest = Sha512::digest(serde_json::to_vec(input).ok()?);
    let groups: Vec<String> = digest
        .chunks_exact(5)
        .take(12)
        .map(|c| c.iter().fold(0u64, |n, b| (n << 8) | u64::from(*b)) % 100_000)
        .map(|n| format!("{n:05}"))
        .collect();
    Some(groups.join(" "))
}

fn active_keys(known: &[KnownDevice], only_trusted: bool) -> Vec<(String, String)> {
    let mut keys: Vec<_> = known
        .iter()
        .filter(|k| k.active && (k.trusted || !only_trusted))
        .map(|k| (k.curve25519.clone(), k.ed25519.clone()))
        .collect();
    keys.sort();
    keys
}
