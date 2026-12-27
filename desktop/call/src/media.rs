//! Ses ve görüntünün nereden geldiği. Uygulama gerçek aygıtları, sınamalar üretilmiş kaynakları verir.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use futures_util::FutureExt;
use libwebrtc::audio_frame::AudioFrame;
use libwebrtc::audio_source::native::NativeAudioSource;
use libwebrtc::audio_track::RtcAudioTrack;
use libwebrtc::peer_connection_factory::PeerConnectionFactory;
use serde::Serialize;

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

/// Paylaşımla giden bilgisayar sesinin verildiği yer: 48 kHz, iki kanal.
#[derive(Clone)]
pub struct SoundSink {
    pub(crate) source: NativeAudioSource,
    pub(crate) live: Arc<AtomicBool>,
}

impl SoundSink {
    /// 10 ms'de iki kanaldan sırayla gelen örnek sayısı.
    pub const CHUNK: usize = 960;

    /// Tam `CHUNK` örnek ister. Kaynağın kuyruğu yok: çağrı beklemez.
    pub fn push(&self, samples: &[i16]) {
        if self.live() {
            let frame = AudioFrame {
                data: samples.into(),
                sample_rate: 48_000,
                num_channels: 2,
                samples_per_channel: Self::CHUNK as u32 / 2,
            };
            let _ = self.source.capture_frame(&frame).now_or_never();
        }
    }

    /// Yanlış olunca yakalama bitmelidir.
    pub fn live(&self) -> bool {
        self.live.load(Ordering::Acquire)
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

    /// Mimir'in kendi çaldığı ses hariç bilgisayardan çıkan ses.
    fn start_sound(&self, _: SoundSink) -> Result<Guard, String> {
        Err("bu sistemde yok".to_owned())
    }

    /// Son açılışta ses neden eksik kaldı; kullanıcıya söylenecek kod.
    fn audio_problem(&self) -> Option<&'static str> {
        None
    }

    /// Hiçbir aygıtı çalıştırmaz, yalnızca adlarını sorar.
    fn list(&self) -> DeviceList {
        DeviceList::default()
    }

    /// Yalnızca adlar; görüntü alınmaz.
    fn sources(&self) -> Sources {
        Sources::default()
    }

    /// `None` sistemin varsayılanıdır. Süren aramada hemen geçerli olur.
    fn choose(&self, _: Choice, _: Option<String>) -> bool {
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Microphone,
    Speaker,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DeviceList {
    pub microphones: Vec<Device>,
    pub speakers: Vec<Device>,
    pub cameras: Vec<Device>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Shareable {
    pub id: String,
    pub title: String,
    /// "screen" ya da "window".
    pub kind: &'static str,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Sources {
    /// Wayland'de listeyi uygulama göremez; seçimi sistemin penceresi yaptırır.
    pub system: bool,
    pub sources: Vec<Shareable>,
}
