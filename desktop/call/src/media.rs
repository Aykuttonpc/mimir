//! Ses ve görüntünün nereden geldiği. Uygulama gerçek aygıtları, sınamalar üretilmiş kaynakları verir.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use libwebrtc::audio_track::RtcAudioTrack;
use libwebrtc::peer_connection_factory::PeerConnectionFactory;

use crate::fanout::Fanout;
use crate::frame::Frame;

/// Bırakılınca aygıtı kapatan tutamak.
pub type Guard = Box<dyn Send>;

/// Yakalanan karelerin verildiği yer.
#[derive(Clone)]
pub struct Sink {
    pub(crate) fanout: Arc<Fanout>,
    pub(crate) live: Arc<AtomicBool>,
    pub(crate) ended: Arc<dyn Fn() + Send + Sync>,
}

impl Sink {
    pub fn push(&self, frame: Frame) {
        if self.live() {
            self.fanout.push(frame);
        }
    }

    /// Yanlış olunca aygıt bırakılmalıdır.
    pub fn live(&self) -> bool {
        self.live.load(Ordering::Acquire)
    }

    /// Aygıt söküldü, pencere kapandı ya da paylaşım sistemden durduruldu.
    pub fn ended(&self) {
        (self.ended)();
    }
}

pub struct Audio {
    pub track: RtcAudioTrack,
    /// Mikrofon yoksa arama yine kurulur; kullanıcıya söylenir.
    pub microphone: bool,
    pub guard: Guard,
}

/// Çağrılar bekletebilir; motor bunları ayrı iş parçacığında çalıştırır.
pub trait Devices: Send + Sync + 'static {
    fn open_audio(&self, factory: &PeerConnectionFactory) -> Result<Audio, String>;
    fn start_camera(&self, device: Option<String>, sink: Sink) -> Result<Guard, String>;
    fn start_screen(&self, source: Option<String>, sink: Sink) -> Result<Guard, String>;
}
