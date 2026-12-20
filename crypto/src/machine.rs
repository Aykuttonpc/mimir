//! İstemcilerin (Kotlin, Swift) UniFFI üzerinden kullandığı üst düzey arayüz.
//!
//! Cihaz kimliğini ve karşı cihazlarla oturumları tek yerde tutar; hangi oturumla
//! şifreleneceği ve gelen zarfın hangisiyle çözüleceği kararı her platformda
//! yeniden yazılmasın.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::{CryptoError, Device, Envelope, IdentityKeys, Session, SignedOneTimeKey, ENVELOPE_PREKEY};

/// İki taraf aynı anda oturum açarsa ya da karşı taraf yeniden kurarsa birden çok
/// oturum oluşur; eskiler yoldaki mesajlar için kısa süre tutulur.
const MAX_SESSIONS_PER_PEER: usize = 4;

const STATE_VERSION: u32 = 1;

struct State {
    device: Device,
    /// Karşı cihazın Curve25519 anahtarı → oturumlar; sonuncusu etkin olandır.
    sessions: HashMap<String, Vec<Session>>,
}

/// Diske yazılan biçim. Her parça saklama anahtarıyla ayrı ayrı şifrelidir;
/// açıkta yalnızca karşı cihazların açık anahtarları kalır.
#[derive(Serialize, Deserialize)]
struct StoredState {
    version: u32,
    account: String,
    sessions: HashMap<String, Vec<String>>,
}

#[derive(uniffi::Object)]
pub struct CryptoMachine {
    state: Mutex<State>,
}

#[uniffi::export]
impl CryptoMachine {
    /// Yeni kimlik anahtarlarıyla sıfırdan bir cihaz oluşturur.
    #[uniffi::constructor]
    pub fn create() -> Arc<Self> {
        Arc::new(Self { state: Mutex::new(State { device: Device::new(), sessions: HashMap::new() }) })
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
        Ok(Arc::new(Self { state: Mutex::new(State { device, sessions }) }))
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
        let stored =
            StoredState { version: STATE_VERSION, account: state.device.pickle(&key)?, sessions };
        serde_json::to_string(&stored).map_err(|_| CryptoError::InvalidPickle)
    }

    pub fn identity_keys(&self) -> IdentityKeys {
        self.lock().device.identity_keys()
    }

    pub fn fingerprint(&self) -> String {
        self.lock().device.fingerprint()
    }

    pub fn sign(&self, message: String) -> String {
        self.lock().device.sign(&message)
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
        let mut state = self.lock();
        let State { device, sessions } = &mut *state;

        if let Some(list) = sessions.get_mut(&peer_curve25519) {
            for index in (0..list.len()).rev() {
                if let Ok(plaintext) = list[index].decrypt(&envelope) {
                    let session = list.remove(index);
                    list.push(session);
                    return Ok(plaintext);
                }
            }
        }

        if envelope.kind != ENVELOPE_PREKEY {
            return Err(if sessions.contains_key(&peer_curve25519) {
                CryptoError::DecryptionFailed
            } else {
                CryptoError::NoSession
            });
        }

        let (session, plaintext) = device.accept_session(&peer_curve25519, &envelope)?;
        push_session(sessions, peer_curve25519, session);
        Ok(plaintext)
    }
}

impl CryptoMachine {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Zehirlenmiş kilitte durum yine de tutarlıdır: vodozemac çağrıları yarıda bırakmaz.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn push_session(sessions: &mut HashMap<String, Vec<Session>>, peer: String, session: Session) {
    let list = sessions.entry(peer).or_default();
    list.push(session);
    if list.len() > MAX_SESSIONS_PER_PEER {
        list.remove(0);
    }
}

/// Rehberden gelen bir anahtarın imzasını doğrular (parmak izi ekranı ve testler için).
#[uniffi::export]
pub fn verify_key_signature(ed25519: String, key: String, signature: String) -> bool {
    crate::verify_signature(&ed25519, &key, &signature).is_ok()
}
