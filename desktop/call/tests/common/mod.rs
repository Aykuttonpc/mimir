//! Üretilmiş ses ve görüntü: gerçek mikrofon, hoparlör, kamera ve ekran hiç açılmaz.
#![allow(dead_code)]

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use libwebrtc::audio_frame::AudioFrame;
use libwebrtc::audio_source::native::NativeAudioSource;
use libwebrtc::audio_source::AudioSourceOptions;
use libwebrtc::peer_connection_factory::native::PeerConnectionFactoryExt;
use libwebrtc::peer_connection_factory::PeerConnectionFactory;
use mimir_call::frame::{Frame, Raw};
use mimir_call::media::{
    Audio, Choice, Device, DeviceList, Devices, Guard, Shareable, Sink, SoundSink, Sources,
};
use mimir_call::{Engine, Kind, LinkReport};
use serde_json::Value;

/// Her katılanın görüntüsü kendi parlaklığında: karışan kareler sınamada görünür.
pub struct Synthetic {
    pub shade: AtomicU8,
    pub camera: (u32, u32, u32),
    pub screen: (u32, u32, u32),
    pub microphones: Arc<AtomicUsize>,
    pub cameras: Arc<AtomicUsize>,
    pub screens: Arc<AtomicUsize>,
    pub sounds: Arc<AtomicUsize>,
    pub soundless: bool,
    /// Karanlık odadaki kamera gibi kumlu görüntü: sıkıştırması zor.
    pub grainy: bool,
    /// Aygıt sökülmüş gibi davranır.
    pub broken: Arc<AtomicBool>,
    pub audio_problem: Option<&'static str>,
}

impl Synthetic {
    pub fn new(shade: u8) -> Self {
        Self {
            shade: AtomicU8::new(shade),
            camera: (1280, 720, 30),
            screen: (1920, 1080, 15),
            microphones: Arc::default(),
            cameras: Arc::default(),
            screens: Arc::default(),
            sounds: Arc::default(),
            soundless: false,
            grainy: false,
            broken: Arc::default(),
            audio_problem: None,
        }
    }
}

struct Running {
    stop: Arc<AtomicBool>,
    open: Arc<AtomicUsize>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.thread.take().unwrap().join().unwrap();
        self.open.fetch_sub(1, Ordering::AcqRel);
    }
}

fn run(
    open: &Arc<AtomicUsize>,
    period: Duration,
    mut step: impl FnMut(u64) -> bool + Send + 'static,
) -> Guard {
    let stop = Arc::new(AtomicBool::new(false));
    open.fetch_add(1, Ordering::AcqRel);
    let flag = stop.clone();
    let thread = std::thread::spawn(move || {
        let begun = Instant::now();
        let mut count = 0;
        while !flag.load(Ordering::Acquire) && step(count) {
            count += 1;
            std::thread::sleep(
                (begun + period * count as u32).saturating_duration_since(Instant::now()),
            );
        }
    });
    Box::new(Running {
        stop,
        open: open.clone(),
        thread: Some(thread),
    })
}

/// Düz zemin üzerinde kayan parlak şerit.
pub fn picture(width: u32, height: u32, shade: u8, step: u64) -> Frame {
    let (w, h) = (width as usize, height as usize);
    let mut data = vec![shade; w * h * 3 / 2];
    data[w * h..].fill(128);
    let row = h / 2 + (step as usize * 4) % (h / 2 - 16);
    data[row * w..(row + 16) * w].fill(235);
    Frame::from_raw(Raw::Nv12, &data, width, height).unwrap()
}

/// Kare başına üretmek sınama derlemesinde yavaş kalır; tek kum dokusu her karede kaydırılır.
fn sand(luma: usize, shade: u8) -> Vec<u8> {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        shade.saturating_add((seed >> 32) as u8 % 12)
    };
    (0..luma * 2).map(|_| next()).collect()
}

impl Synthetic {
    fn video(
        &self,
        open: &Arc<AtomicUsize>,
        (width, height, fps): (u32, u32, u32),
        sink: Sink,
    ) -> Guard {
        let (shade, broken) = (self.shade.load(Ordering::Acquire), self.broken.clone());
        let luma = (width * height) as usize;
        let sand = self.grainy.then(|| sand(luma, shade));
        run(open, Duration::from_secs(1) / fps, move |step| {
            if broken.load(Ordering::Acquire) {
                sink.ended();
                return false;
            }
            sink.push(match &sand {
                Some(sand) => {
                    let mut data = vec![128; luma * 3 / 2];
                    data[..luma].copy_from_slice(&sand[step as usize * 7919 % luma..][..luma]);
                    Frame::from_raw(Raw::Nv12, &data, width, height).unwrap()
                }
                None => picture(width, height, shade, step),
            });
            true
        })
    }
}

impl Devices for Synthetic {
    fn open_audio(&self, factory: &PeerConnectionFactory) -> Result<Audio, String> {
        // Kuyruksuz açılır: kütüphanenin kuyruklu kaynağı silinirken zamanlayıcısı boşalan belleğe dokunup çökertiyor.
        let source = NativeAudioSource::new(AudioSourceOptions::default(), 48_000, 1, 0);
        let track = factory.create_audio_track("ses", source.clone());
        let handle = tokio::runtime::Handle::current();
        let guard = run(&self.microphones, Duration::from_millis(10), move |step| {
            let data: Vec<i16> = (0..480)
                .map(|i| {
                    ((step * 480 + i) as f64 * 440.0 * std::f64::consts::TAU / 48_000.0).sin()
                        * 9000.0
                })
                .map(|v| v as i16)
                .collect();
            let frame = AudioFrame {
                data: data.into(),
                sample_rate: 48_000,
                num_channels: 1,
                samples_per_channel: 480,
            };
            let _ = handle.block_on(source.capture_frame(&frame));
            true
        });
        Ok(Audio {
            track,
            microphone: true,
            guard,
        })
    }

    fn audio_problem(&self) -> Option<&'static str> {
        self.audio_problem
    }

    fn start_camera(&self, _: Option<String>, sink: Sink) -> Result<Guard, String> {
        Ok(self.video(&self.cameras, self.camera, sink))
    }

    fn start_screen(&self, _: Option<String>, sink: Sink) -> Result<Guard, String> {
        Ok(self.video(&self.screens, self.screen, sink))
    }

    fn start_sound(&self, sink: SoundSink) -> Result<Guard, String> {
        if self.soundless {
            return Err("sınama".to_owned());
        }
        Ok(run(&self.sounds, Duration::from_millis(10), move |step| {
            let tone = |i: usize| {
                let at = (step as usize * 480 + i / 2) as f64 / 48_000.0;
                (at * 660.0 * std::f64::consts::TAU).sin() * 9000.0
            };
            sink.push(&(0..SoundSink::CHUNK).map(|i| tone(i) as i16).collect::<Vec<_>>());
            true
        }))
    }

    fn list(&self) -> DeviceList {
        let named = |name: &str| {
            (1..3)
                .map(|i| Device {
                    id: format!("{name}{i}"),
                    name: format!("Sanal {name} {i}"),
                })
                .collect()
        };
        DeviceList {
            microphones: named("mikrofon"),
            speakers: named("hoparlör"),
            cameras: named("kamera"),
        }
    }

    fn sources(&self) -> Sources {
        let one = |id: &str, title: &str, kind| Shareable {
            id: id.into(),
            title: title.into(),
            kind,
        };
        Sources {
            system: false,
            sources: vec![
                one("screen:1", "", "screen"),
                one("window:7", "Belge", "window"),
            ],
        }
    }

    fn choose(&self, _: Choice, _: Option<String>) -> bool {
        true
    }
}

#[track_caller]
pub fn until<T>(what: &str, limit: Duration, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(Instant::now() < deadline, "süre doldu: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn peers(engine: &Engine) -> Vec<Value> {
    engine.state()["peers"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

pub fn session(engine: &Engine) -> String {
    engine.state()["session"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// Karşıdaki oturumdan gelen son karenin boyu ve zemin parlaklığı.
pub fn seen(engine: &Engine, from: &str, kind: Kind) -> Option<(u32, u32, u8)> {
    let (_, frame) = engine.hub().latest(&(from.to_owned(), kind))?;
    let (luma, _, _) = frame.planes();
    Some((
        frame.width(),
        frame.height(),
        luma[(frame.width() * 4 + 4) as usize],
    ))
}

pub fn link(engine: &Engine, to: &str) -> Option<LinkReport> {
    engine.report().into_iter().find(|r| r.session == to)
}

pub fn near(a: u8, b: u8) -> bool {
    a.abs_diff(b) <= 6
}
