//! Bir yakalamayı bağlantılara dağıtır. Her bağlantının kendi kaynağı vardır: ortak kaynakta
//! en yavaş izleyicinin sınırı herkese uygulanırdı.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use libwebrtc::video_frame::{VideoFrame, VideoRotation};
use libwebrtc::video_source::native::NativeVideoSource;

use crate::frame::Frame;
use crate::hub::{Hub, Key};

/// Gönderilecek görüntünün üst sınırı.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quality {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u64,
}

impl Quality {
    pub const SMALL: Self = Self { width: 320, height: 180, fps: 15, bitrate: 150_000 };

    /// Büyük görüntüyü isteyen arttıkça her biri küçülür: her izleyici ayrı kodlama demektir.
    pub fn large(watchers: usize) -> Self {
        match watchers {
            0..=2 => Self { width: 1280, height: 720, fps: 30, bitrate: 1_500_000 },
            3..=4 => Self { width: 960, height: 540, fps: 24, bitrate: 900_000 },
            _ => Self { width: 640, height: 360, fps: 20, bitrate: 500_000 },
        }
    }

    pub fn screen(watchers: usize) -> Self {
        let bitrate = (4_000_000 / watchers.max(1) as u64).clamp(300_000, 2_500_000);
        Self { width: 1920, height: 1920, fps: 15, bitrate }
    }

    /// Dar hatta tam boy ekranın ilk karesi yarım dakikada bile tamamlanmıyor.
    pub fn narrow(self) -> Self {
        Self { width: self.width.min(1280), height: self.height.min(1280), ..self }
    }
}

struct Output {
    source: NativeVideoSource,
    quality: Quality,
    due: Instant,
}

/// Durağan ekranda aynı kare seyrek gönderilir; yeni katılan ve netleşme için tümden kesilmez.
const STILL: Duration = Duration::from_millis(250);

pub struct Fanout {
    outputs: Mutex<HashMap<String, Output>>,
    preview: (Arc<Hub>, Key),
    last: Mutex<Option<(Frame, Instant)>>,
    started: Instant,
}

impl Fanout {
    pub fn new(hub: Arc<Hub>, preview: Key) -> Arc<Self> {
        Arc::new(Self { outputs: Mutex::default(), preview: (hub, preview), last: Mutex::new(None), started: Instant::now() })
    }

    /// `quality` None ise o bağlantıya kare gitmez.
    pub fn set(&self, link: &str, target: Option<(NativeVideoSource, Quality)>) {
        let mut outputs = self.outputs.lock().unwrap();
        match target {
            Some((source, quality)) => {
                outputs.insert(link.to_owned(), Output { source, quality, due: Instant::now() });
            }
            None => {
                outputs.remove(link);
            }
        }
    }

    /// Yakalama iş parçacığından çağrılır.
    pub fn push(&self, frame: Frame) {
        self.push_at(frame, Instant::now())
    }

    fn push_at(&self, frame: Frame, now: Instant) {
        {
            let mut last = self.last.lock().unwrap();
            if let Some((shown, at)) = &*last {
                if now.duration_since(*at) < STILL && shown.same_picture(&frame) {
                    return;
                }
            }
            *last = Some((frame.clone(), now));
        }
        self.preview.0.put(&self.preview.1, frame.clone());
        let mut scaled: Vec<((u32, u32), Frame)> = Vec::new();
        let timestamp_us = self.started.elapsed().as_micros() as i64 + 1;
        let mut ready = Vec::new();
        for output in self.outputs.lock().unwrap().values_mut() {
            let gap = Duration::from_secs(1) / output.quality.fps;
            // Yarım kare pay: 30 karelik kameradan 15 seçerken titreşim kare düşürmesin.
            if now + gap / 4 < output.due {
                continue;
            }
            output.due = (output.due + gap).max(now);
            let size = (output.quality.width, output.quality.height);
            let picture = match scaled.iter().find(|(s, _)| *s == size) {
                Some((_, picture)) => picture.clone(),
                None => {
                    let picture = frame.fit(size.0, size.1);
                    scaled.push((size, picture.clone()));
                    picture
                }
            };
            ready.push((output.source.clone(), picture));
        }
        // Kilit bırakıldıktan sonra verilir: kodlayıcı kuyruğu düğme tıklamasını bekletmesin.
        for (source, buffer) in ready {
            source.capture_frame(&VideoFrame { rotation: VideoRotation::VideoRotation0, timestamp_us, frame_metadata: None, buffer });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Raw;
    use crate::hub::Kind;

    fn frame(shade: u8) -> Frame {
        let mut data = vec![shade; 64 * 48 * 3 / 2];
        data[64 * 48..].fill(128);
        Frame::from_raw(Raw::Nv12, &data, 64, 48).unwrap()
    }

    #[test]
    fn izleyici_arttikca_goruntu_kuculur() {
        assert_eq!(Quality::large(1).height, 720);
        assert_eq!(Quality::large(3).height, 540);
        assert_eq!(Quality::large(7).height, 360);
        assert_eq!(Quality::screen(1).bitrate, 2_500_000);
        assert_eq!(Quality::screen(4).bitrate, 1_000_000);
        assert_eq!(Quality::screen(0), Quality::screen(1));
    }

    #[test]
    fn duragan_ekran_seyrek_degisen_ekran_hemen_gider() {
        let hub = Arc::new(Hub::default());
        let key = ("ben".to_owned(), Kind::Screen);
        hub.show(std::iter::once(key.clone()).collect());
        let fanout = Fanout::new(hub.clone(), key.clone());
        let seq = || hub.latest(&key).map_or(0, |(seq, _)| seq);
        let begun = Instant::now();
        fanout.push_at(frame(10), begun);
        let first = seq();
        assert!(first > 0);
        fanout.push_at(frame(10), begun + Duration::from_millis(66));
        assert_eq!(seq(), first);
        fanout.push_at(frame(10), begun + Duration::from_millis(260));
        assert_ne!(seq(), first);
        let second = seq();
        fanout.push_at(frame(90), begun + Duration::from_millis(270));
        assert_ne!(seq(), second);
    }
}
