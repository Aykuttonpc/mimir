//! Motorun gerçek `Link`'i; yalnızca kurulanları listeler ki sınama bütün ölçümlere ulaşsın.

use std::ops::Deref;
use std::sync::{Arc, Mutex, Weak};

use libwebrtc::audio_track::RtcAudioTrack;
use libwebrtc::media_stream_track::MediaStreamTrack;
use libwebrtc::peer_connection_factory::{IceServer, PeerConnectionFactory};
use libwebrtc::RtcError;
use mimir_crypto::call::LinkState;
use tokio::sync::mpsc::UnboundedSender;

#[allow(dead_code)]
#[path = "../../src/link.rs"]
mod real;

pub use real::ice_servers;

/// Bağlantıyı kuran kişinin ağ ad alanı ve bağlantı.
static MADE: Mutex<Vec<(String, Weak<real::Link>)>> = Mutex::new(Vec::new());

pub struct Link(Arc<real::Link>);

impl Deref for Link {
    type Target = real::Link;

    fn deref(&self) -> &real::Link {
        &self.0
    }
}

impl Link {
    pub fn new(
        factory: &PeerConnectionFactory,
        servers: Vec<IceServer>,
        microphone: &RtcAudioTrack,
        sound: &RtcAudioTrack,
        session: String,
        states: UnboundedSender<LinkState>,
    ) -> Result<Self, RtcError> {
        let link = Arc::new(real::Link::new(factory, servers, microphone, sound, session, states)?);
        let mut made = MADE.lock().unwrap();
        made.retain(|(_, link)| link.strong_count() > 0);
        made.push((crate::net::here(), Arc::downgrade(&link)));
        Ok(Self(link))
    }
}

/// O ağdaki kişinin şu an açık bağlantıları, eskiden yeniye.
pub fn of(place: &str) -> Vec<Arc<real::Link>> {
    MADE.lock().unwrap().iter().filter(|(p, _)| p == place).filter_map(|(_, link)| link.upgrade()).collect()
}

/// Karşıdan gelen ses izi.
pub fn voice(link: &real::Link) -> Option<RtcAudioTrack> {
    match link.pc.transceivers().first()?.receiver().track()? {
        MediaStreamTrack::Audio(track) => Some(track),
        MediaStreamTrack::Video(_) => None,
    }
}
