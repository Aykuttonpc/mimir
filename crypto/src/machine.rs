//! İstemcilerin (Kotlin, Swift) UniFFI üzerinden kullandığı üst düzey arayüz.
//!
//! Cihaz kimliğini ve karşı cihazlarla oturumları tek yerde tutar; hangi oturumla
//! şifreleneceği ve gelen zarfın hangisiyle çözüleceği kararı her platformda
//! yeniden yazılmasın.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::protocol::{normalize, KnownDevice};
use crate::{CryptoError, Device, Envelope, IdentityKeys, Session, SignedOneTimeKey, ENVELOPE_PREKEY};

/// İki taraf aynı anda oturum açarsa ya da karşı taraf yeniden kurarsa birden çok
/// oturum oluşur; eskiler yoldaki mesajlar için kısa süre tutulur.
const MAX_SESSIONS_PER_PEER: usize = 4;

const STATE_VERSION: u32 = 2;

pub(crate) struct State {
    pub(crate) user_id: String,
    pub(crate) device: Device,
    /// Karşı cihazın Curve25519 anahtarı → oturumlar; sonuncusu etkin olandır.
    pub(crate) sessions: HashMap<String, Vec<Session>>,
    /// Kullanıcı → görülen cihazları. Bir kez sabitlenen anahtar sessizce değişmez.
    pub(crate) peers: BTreeMap<String, Vec<KnownDevice>>,
    /// Birebir sohbet → karşı kullanıcı.
    pub(crate) direct: BTreeMap<String, String>,
    /// Kabul edilmiş gelen oturumlar. Yedek anahtarla açılan ilk mesaj, bu liste
    /// olmasa yeniden gönderildiğinde ikinci kez çözülürdü.
    accepted: BTreeSet<String>,
}

/// Diske yazılan biçim. Her parça saklama anahtarıyla ayrı ayrı şifrelidir;
/// açıkta yalnızca kimlikler ve karşı cihazların açık anahtarları kalır.
#[derive(Serialize, Deserialize)]
struct StoredState {
    version: u32,
    user_id: String,
    account: String,
    sessions: HashMap<String, Vec<String>>,
    peers: BTreeMap<String, Vec<KnownDevice>>,
    direct: BTreeMap<String, String>,
    accepted: BTreeSet<String>,
}

#[derive(uniffi::Object)]
pub struct CryptoMachine {
    state: Mutex<State>,
}

#[uniffi::export]
impl CryptoMachine {
    /// Yeni kimlik anahtarlarıyla sıfırdan bir cihaz oluşturur.
    #[uniffi::constructor]
    pub fn create(user_id: String) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                user_id: normalize(&user_id),
                device: Device::new(),
                sessions: HashMap::new(),
                peers: BTreeMap::new(),
                direct: BTreeMap::new(),
                accepted: BTreeSet::new(),
            }),
        })
    }

    /// `export_state` çıktısından geri yükler.
    #[uniffi::constructor]
    pub fn restore(stored: String, key: Vec<u8>) -> Result<Arc<Self>, CryptoError> {
        let stored: StoredState =
            serde_json::from_str(&stored).map_err(|_| CryptoError::InvalidPickle)?;
        if stored.version != STATE_VERSION {
            return Err(CryptoError::InvalidPickle);
        }
        let device = Device::from_pickle(&stored.account, &key)?;
        let mut sessions = HashMap::new();
        for (peer, pickles) in stored.sessions {
            let restored = pickles
                .iter()
                .map(|p| Session::from_pickle(p, &key))
                .collect::<Result<Vec<_>, _>>()?;
            sessions.insert(peer, restored);
        }
        Ok(Arc::new(Self {
            state: Mutex::new(State {
                user_id: stored.user_id,
                device,
                sessions,
                peers: stored.peers,
                direct: stored.direct,
                accepted: stored.accepted,
            }),
        }))
    }

    /// Diske yazılacak şifreli durum. Durumu değiştiren her çağrıdan sonra yazılmalı:
    /// eski duruma dönülürse oturumlar karşı tarafla uyuşmaz olur.
    pub fn export_state(&self, key: Vec<u8>) -> Result<String, CryptoError> {
        let state = self.lock();
        let mut sessions = HashMap::new();
        for (peer, list) in &state.sessions {
            let pickles = list.iter().map(|s| s.pickle(&key)).collect::<Result<Vec<_>, _>>()?;
            sessions.insert(peer.clone(), pickles);
        }
        let stored = StoredState {
            version: STATE_VERSION,
            user_id: state.user_id.clone(),
            account: state.device.pickle(&key)?,
            sessions,
            peers: state.peers.clone(),
            direct: state.direct.clone(),
            accepted: state.accepted.clone(),
        };
        serde_json::to_string(&stored).map_err(|_| CryptoError::InvalidPickle)
    }

    pub fn identity_keys(&self) -> IdentityKeys {
        self.lock().device.identity_keys()
    }

    /// Cihazı rehbere kaydederken sunulan imza: iki kimlik anahtarını hesaba bağlar.
    pub fn registration_signature(&self) -> String {
        let state = self.lock();
        let curve = state.device.identity_keys().curve25519;
        state.device.sign(&crate::protocol::device_message(&state.user_id, &curve))
    }

    pub fn generate_one_time_keys(&self, count: u32) -> Vec<SignedOneTimeKey> {
        self.lock().device.generate_one_time_keys(count as usize)
    }

    pub fn unpublished_one_time_keys(&self) -> Vec<SignedOneTimeKey> {
        self.lock().device.unpublished_one_time_keys()
    }

    pub fn generate_fallback_key(&self) -> Option<SignedOneTimeKey> {
        self.lock().device.generate_fallback_key()
    }

    pub fn unpublished_fallback_key(&self) -> Option<SignedOneTimeKey> {
        self.lock().device.unpublished_fallback_key()
    }

    pub fn mark_keys_as_published(&self) {
        self.lock().device.mark_keys_as_published()
    }

    pub fn max_one_time_keys(&self) -> u32 {
        self.lock().device.max_one_time_keys() as u32
    }
}

// Alt düzey işlemler; istemciler bunların yerine `protocol` arayüzünü kullanır.
impl CryptoMachine {
    pub fn has_session(&self, peer_curve25519: String) -> bool {
        self.lock().sessions.get(&peer_curve25519).is_some_and(|list| !list.is_empty())
    }

    /// Rehberden alınan anahtarlarla giden oturum açar ve onu etkin oturum yapar.
    pub fn start_session(
        &self,
        peer_curve25519: String,
        peer_ed25519: String,
        one_time_key: String,
        one_time_key_signature: String,
    ) -> Result<(), CryptoError> {
        let mut state = self.lock();
        let session = state.device.start_session(
            &peer_curve25519,
            &peer_ed25519,
            &one_time_key,
            &one_time_key_signature,
        )?;
        push_session(&mut state.sessions, peer_curve25519, session);
        Ok(())
    }

    pub fn encrypt(&self, peer_curve25519: String, plaintext: String) -> Result<Envelope, CryptoError> {
        let mut state = self.lock();
        let session = state
            .sessions
            .get_mut(&peer_curve25519)
            .and_then(|list| list.last_mut())
            .ok_or(CryptoError::NoSession)?;
        session.encrypt(&plaintext)
    }

    /// Zarfı eldeki oturumlarla çözer; hiçbiri uymuyorsa ve zarf oturum açan
    /// ilk mesajsa yeni gelen oturum kurar. Çözen oturum etkin oturum olur:
    /// iki taraf aynı anda oturum açtıysa böylece tek oturumda buluşurlar.
    pub fn decrypt(&self, peer_curve25519: String, envelope: Envelope) -> Result<String, CryptoError> {
        self.lock().decrypt(&peer_curve25519, &envelope)
    }

    pub(crate) fn user_id(&self) -> String {
        self.lock().user_id.clone()
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        // Zehirlenmiş kilitte durum yine de tutarlıdır: vodozemac çağrıları yarıda bırakmaz.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl State {
    pub(crate) fn decrypt(&mut self, peer: &str, envelope: &Envelope) -> Result<String, CryptoError> {
        if let Some(list) = self.sessions.get_mut(peer) {
            for index in (0..list.len()).rev() {
                if let Ok(plaintext) = list[index].decrypt(envelope) {
                    let session = list.remove(index);
                    list.push(session);
                    return Ok(plaintext);
                }
            }
        }

        if envelope.kind != ENVELOPE_PREKEY {
            return Err(if self.sessions.contains_key(peer) {
                CryptoError::DecryptionFailed
            } else {
                CryptoError::NoSession
            });
        }

        let (session, plaintext) = self.device.accept_session(peer, envelope)?;
        if !self.accepted.insert(session.session_id()) {
            return Err(CryptoError::DecryptionFailed);
        }
        push_session(&mut self.sessions, peer.to_owned(), session);
        Ok(plaintext)
    }
}

pub(crate) fn push_session(sessions: &mut HashMap<String, Vec<Session>>, peer: String, session: Session) {
    let list = sessions.entry(peer).or_default();
    list.push(session);
    if list.len() > MAX_SESSIONS_PER_PEER {
        list.remove(0);
    }
}
