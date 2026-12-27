//! Mimir uçtan uca şifreleme çekirdeği (ADR-024).
//!
//! Kripto burada yazılmaz; `vodozemac` (Olm) sarılır. Arayüz bilerek dizge
//! tabanlıdır: Kotlin, Swift ve Tauri aynı tipleri sorunsuz taşıyabilsin.

pub mod call;
mod group;
pub mod group_flow;
mod machine;
mod photo;
mod protocol;

pub use call::{
    CallAction, CallCore, CallEvent, CallView, Encoding, LinkState, Participant, PeerStatus, PeerView, SendOutcome,
    SendPlan, Showing, SignalKind, Source, Stage,
};
pub use group::{
    group_header, ClaimedPackage, GroupChange, GroupDevice, GroupEpochInfo, GroupError, GroupLeaf,
    GroupMachine, GroupPlan, KeyPackageUpload, LeafStatus, OutgoingCommit, StateChanges, StatePart,
};
pub use machine::CryptoMachine;
pub use photo::{
    body_kind, body_preview, open_photo, photo_body, seal_photo, text_body, BodyKind, PhotoNote, SealedPhoto,
    MAX_PHOTO_BYTES, MAX_PHOTO_SIDE,
};
pub use protocol::{
    ApprovedBy, ClaimedKey, DirectoryDevice, Item, ItemKind, KnownDevice, OpenedItem, PeerTrust,
    is_sealed,
};

uniffi::setup_scaffolding!();

use vodozemac::olm::{
    Account, AccountPickle, OlmMessage, Session as OlmSession, SessionConfig, SessionPickle,
};
use vodozemac::{base64_decode, base64_encode, Curve25519PublicKey, Ed25519PublicKey, Ed25519Signature};

/// Saklama anahtarı uzunluğu; platformun güvenli deposunda tutulur.
pub const PICKLE_KEY_LEN: usize = 32;

#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum CryptoError {
    #[error("anahtar biçimi geçersiz")]
    InvalidKey,
    #[error("imza geçersiz")]
    InvalidSignature,
    #[error("mesaj biçimi geçersiz")]
    InvalidMessage,
    #[error("mesaj şifrelenemedi")]
    EncryptionFailed,
    #[error("mesaj çözülemedi")]
    DecryptionFailed,
    #[error("oturum kurulamadı")]
    SessionCreationFailed,
    #[error("saklanan durum okunamadı")]
    InvalidPickle,
    #[error("saklama anahtarı 32 bayt olmalı")]
    InvalidPickleKey,
    #[error("bu cihazla kurulmuş oturum yok")]
    NoSession,
    #[error("gönderen cihaz rehberde yok")]
    UnknownDevice,
    #[error("cihaz henüz onaylanmadı")]
    UntrustedDevice,
    #[error("mesaj bu cihaz için şifrelenmemiş")]
    NotForThisDevice,
    #[error("mesajın içindeki bilgiler sunucunun bildirdiğiyle uyuşmuyor")]
    ContextMismatch,
    #[error("fotoğraf bozuk ya da desteklenmiyor")]
    InvalidPhoto,
}

/// Cihazın sunucuya yüklediği açık kimlik anahtarları (base64).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct IdentityKeys {
    pub curve25519: String,
    pub ed25519: String,
}

/// Sunucuya yüklenecek tek kullanımlık anahtar; imza cihazın Ed25519 anahtarıyladır.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignedOneTimeKey {
    pub key_id: String,
    pub key: String,
    pub signature: String,
}

/// Sunucunun taşıdığı şifreli zarf. `kind` 0 ise oturum açan ilk mesajdır.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Envelope {
    pub kind: u8,
    pub body: String,
}

pub const ENVELOPE_PREKEY: u8 = 0;
pub const ENVELOPE_NORMAL: u8 = 1;

/// Bir cihazın uzun ömürlü kimliği ve tek kullanımlık anahtar havuzu.
pub struct Device {
    account: Account,
}

impl Default for Device {
    fn default() -> Self {
        Self::new()
    }
}

impl Device {
    pub fn new() -> Self {
        Self { account: Account::new() }
    }

    pub fn identity_keys(&self) -> IdentityKeys {
        IdentityKeys {
            curve25519: self.account.curve25519_key().to_base64(),
            ed25519: self.account.ed25519_key().to_base64(),
        }
    }

    pub fn sign(&self, message: &str) -> String {
        self.account.sign(message.as_bytes()).to_base64()
    }

    /// Yeni tek kullanımlık anahtarlar üretir ve yüklenmeye hazır, imzalı halde döndürür.
    /// Yükleme başarılı olunca `mark_keys_as_published` çağrılmalı.
    pub fn generate_one_time_keys(&mut self, count: usize) -> Vec<SignedOneTimeKey> {
        self.account.generate_one_time_keys(count);
        self.unpublished_one_time_keys()
    }

    /// Henüz yüklenmemiş anahtarlar; yükleme yarıda kaldıysa yeniden denemek için.
    pub fn unpublished_one_time_keys(&self) -> Vec<SignedOneTimeKey> {
        self.account
            .one_time_keys()
            .into_iter()
            .map(|(id, key)| {
                let key = key.to_base64();
                SignedOneTimeKey {
                    key_id: id.to_base64(),
                    signature: self.sign(&key),
                    key,
                }
            })
            .collect()
    }

    /// Tek kullanımlık anahtarlar tükendiğinde verilen yedek anahtarı yeniler.
    /// Eskisi, yoldaki mesajlar çözülebilsin diye bir sonraki yenilemeye kadar tutulur.
    pub fn generate_fallback_key(&mut self) -> Option<SignedOneTimeKey> {
        self.account.generate_fallback_key();
        self.unpublished_fallback_key()
    }

    pub fn unpublished_fallback_key(&self) -> Option<SignedOneTimeKey> {
        self.account.fallback_key().into_iter().next().map(|(id, key)| {
            let key = key.to_base64();
            SignedOneTimeKey { key_id: id.to_base64(), signature: self.sign(&key), key }
        })
    }

    pub fn mark_keys_as_published(&mut self) {
        self.account.mark_keys_as_published();
    }

    pub fn max_one_time_keys(&self) -> usize {
        self.account.max_number_of_one_time_keys()
    }

    /// Karşı tarafın rehberden alınan anahtarlarıyla giden oturum açar.
    /// Tek kullanımlık anahtarın imzası önce doğrulanır: sunucu araya kendi anahtarını koyamasın.
    pub fn start_session(
        &self,
        their_curve25519: &str,
        their_ed25519: &str,
        their_one_time_key: &str,
        one_time_key_signature: &str,
    ) -> Result<Session, CryptoError> {
        verify_signature(their_ed25519, their_one_time_key, one_time_key_signature)?;
        let identity = curve_key(their_curve25519)?;
        let one_time = curve_key(their_one_time_key)?;
        let inner = self
            .account
            .create_outbound_session(SessionConfig::version_1(), identity, one_time)
            .map_err(|_| CryptoError::SessionCreationFailed)?;
        Ok(Session { inner })
    }

    /// Gelen ilk mesajdan oturum kurar ve o mesajın açık metnini döndürür.
    pub fn accept_session(
        &mut self,
        their_curve25519: &str,
        envelope: &Envelope,
    ) -> Result<(Session, String), CryptoError> {
        let identity = curve_key(their_curve25519)?;
        let OlmMessage::PreKey(prekey) = envelope.to_olm()? else {
            return Err(CryptoError::InvalidMessage);
        };
        let result = self
            .account
            .create_inbound_session(SessionConfig::version_1(), identity, &prekey)
            .map_err(|_| CryptoError::SessionCreationFailed)?;
        let plaintext =
            String::from_utf8(result.plaintext).map_err(|_| CryptoError::InvalidMessage)?;
        Ok((Session { inner: result.session }, plaintext))
    }

    /// Diske yazılacak şifreli durum.
    pub fn pickle(&self, key: &[u8]) -> Result<String, CryptoError> {
        Ok(self.account.pickle().encrypt(&pickle_key(key)?))
    }

    pub fn from_pickle(pickle: &str, key: &[u8]) -> Result<Self, CryptoError> {
        let pickle = AccountPickle::from_encrypted(pickle, &pickle_key(key)?)
            .map_err(|_| CryptoError::InvalidPickle)?;
        Ok(Self { account: Account::from_pickle(pickle) })
    }
}

/// İki cihaz arasındaki Double Ratchet oturumu.
pub struct Session {
    inner: OlmSession,
}

impl Session {
    pub fn session_id(&self) -> String {
        self.inner.session_id()
    }

    pub fn encrypt(&mut self, plaintext: &str) -> Result<Envelope, CryptoError> {
        let message = self.inner.encrypt(plaintext).map_err(|_| CryptoError::EncryptionFailed)?;
        Ok(Envelope::from_olm(message))
    }

    pub fn decrypt(&mut self, envelope: &Envelope) -> Result<String, CryptoError> {
        let bytes = self
            .inner
            .decrypt(&envelope.to_olm()?)
            .map_err(|_| CryptoError::DecryptionFailed)?;
        String::from_utf8(bytes).map_err(|_| CryptoError::InvalidMessage)
    }

    pub fn pickle(&self, key: &[u8]) -> Result<String, CryptoError> {
        Ok(self.inner.pickle().encrypt(&pickle_key(key)?))
    }

    pub fn from_pickle(pickle: &str, key: &[u8]) -> Result<Self, CryptoError> {
        let pickle = SessionPickle::from_encrypted(pickle, &pickle_key(key)?)
            .map_err(|_| CryptoError::InvalidPickle)?;
        Ok(Self { inner: OlmSession::from_pickle(pickle) })
    }
}

impl Envelope {
    fn from_olm(message: OlmMessage) -> Self {
        let (kind, body) = message.to_parts();
        Self { kind: kind as u8, body: base64_encode(body) }
    }

    fn to_olm(&self) -> Result<OlmMessage, CryptoError> {
        let body = base64_decode(&self.body).map_err(|_| CryptoError::InvalidMessage)?;
        OlmMessage::from_parts(self.kind as usize, &body).map_err(|_| CryptoError::InvalidMessage)
    }
}

/// Rehberden gelen bir anahtarın, sahibinin Ed25519 anahtarıyla imzalandığını doğrular.
pub fn verify_signature(ed25519: &str, message: &str, signature: &str) -> Result<(), CryptoError> {
    let key = Ed25519PublicKey::from_base64(ed25519).map_err(|_| CryptoError::InvalidKey)?;
    let signature =
        Ed25519Signature::from_base64(signature).map_err(|_| CryptoError::InvalidSignature)?;
    key.verify(message.as_bytes(), &signature).map_err(|_| CryptoError::InvalidSignature)
}

fn curve_key(base64: &str) -> Result<Curve25519PublicKey, CryptoError> {
    Curve25519PublicKey::from_base64(base64).map_err(|_| CryptoError::InvalidKey)
}

fn pickle_key(key: &[u8]) -> Result<[u8; PICKLE_KEY_LEN], CryptoError> {
    key.try_into().map_err(|_| CryptoError::InvalidPickleKey)
}
