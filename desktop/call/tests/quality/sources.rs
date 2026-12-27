//! Üretilmiş konuşma, kamera ve ekran. Hiçbir gerçek aygıt açılmaz, hiçbir ses çalınmaz.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use libwebrtc::audio_frame::AudioFrame;
use libwebrtc::audio_source::native::NativeAudioSource;
use libwebrtc::audio_source::AudioSourceOptions;
use libwebrtc::peer_connection_factory::native::PeerConnectionFactoryExt;
use libwebrtc::peer_connection_factory::PeerConnectionFactory;

use crate::frame::{Frame, Raw};
use crate::hub::Kind;
use crate::media::{Audio, Devices, Guard, Sink};

pub const RATE: usize = 48_000;
/// 10 ms.
pub const CHUNK: usize = RATE / 100;
pub const LOOP_SECONDS: usize = 40;
/// Bu adla başlayan iş parçacıkları üretim yüküdür; işlemci ölçümüne girmez.
pub const OWN_THREAD: &str = "sentez";

struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + self.roll() * (high - low)
    }
}

/// Konuşmaya benzer ses: düz ton verilse kodlayıcı müzik sanıp konuşma onarımını kapatırdı.
pub fn speech(speaker: usize) -> Arc<Vec<i16>> {
    static MADE: Mutex<Vec<(usize, Arc<Vec<i16>>)>> = Mutex::new(Vec::new());
    let mut made = MADE.lock().unwrap();
    if let Some((_, voice)) = made.iter().find(|(s, _)| *s == speaker) {
        return voice.clone();
    }
    const VOWELS: [[f64; 3]; 6] =
        [[730., 1090., 2440.], [270., 2290., 3010.], [300., 870., 2240.], [530., 1840., 2480.], [570., 840., 2410.], [440., 1020., 2240.]];
    let mut dice = Dice(0x9e37_79b9 + speaker as u64 * 7919);
    let base = 105.0 + 25.0 * (speaker % 5) as f64;
    let total = RATE * LOOP_SECONDS;
    let mut out: Vec<f64> = Vec::with_capacity(total + RATE);
    let (mut phase, mut memory) = (0.0, [[0.0f64; 2]; 3]);
    let mut left = 5;
    while out.len() < total {
        if left == 0 {
            left = dice.between(4.0, 9.0) as usize;
            let pause = (dice.between(0.15, 0.45) * RATE as f64) as usize;
            out.resize(out.len() + pause, 0.0);
            continue;
        }
        left -= 1;
        // Ünsüz: kısa hışırtı.
        let hiss = (dice.between(0.02, 0.06) * RATE as f64) as usize;
        let mut last = 0.0;
        for i in 0..hiss {
            let white = dice.between(-1.0, 1.0);
            out.push((white - 0.7 * last) * 0.12 * (i as f64 / hiss as f64 * std::f64::consts::PI).sin());
            last = white;
        }
        let (from, to) = (VOWELS[dice.between(0.0, 5.99) as usize], VOWELS[dice.between(0.0, 5.99) as usize]);
        let length = (dice.between(0.09, 0.2) * RATE as f64) as usize;
        let (pitch, slide, loud) = (base * dice.between(0.85, 1.25), dice.between(-0.15, 0.15), dice.between(0.6, 1.0));
        for i in 0..length {
            let at = i as f64 / length as f64;
            phase += pitch * (1.0 + slide * at) / RATE as f64;
            let mut pulse = 0.0;
            if phase >= 1.0 {
                phase -= 1.0;
                pulse = 1.0;
            }
            let mut sum = 0.0;
            for (n, state) in memory.iter_mut().enumerate() {
                let formant = from[n] + (to[n] - from[n]) * at;
                let radius = (-std::f64::consts::PI * (60.0 + 40.0 * n as f64) / RATE as f64).exp();
                let turn = 2.0 * radius * (std::f64::consts::TAU * formant / RATE as f64).cos();
                let value = pulse + turn * state[0] - radius * radius * state[1];
                *state = [value, state[0]];
                sum += value * (std::f64::consts::TAU * formant / RATE as f64).sin() / (1.0 + n as f64 * 0.8);
            }
            out.push(sum * loud * (at * std::f64::consts::PI).sin().sqrt() + dice.between(-0.002, 0.002));
        }
    }
    out.truncate(total);
    let peak = out.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let voice: Arc<Vec<i16>> = Arc::new(out.iter().map(|v| (v / peak * 14_000.0) as i16).collect());
    made.push((speaker, voice.clone()));
    voice
}

struct Running {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.thread.take().unwrap().join();
    }
}

fn every(period: Duration, mut step: impl FnMut(u64, Instant) + Send + 'static) -> Guard {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let work = move || {
        let begun = Instant::now();
        let mut count = 0u64;
        while !flag.load(Ordering::Acquire) {
            step(count, begun);
            count += 1;
            std::thread::sleep((begun + period.mul_f64(count as f64)).saturating_duration_since(Instant::now()));
        }
    };
    let thread = std::thread::Builder::new().name(OWN_THREAD.into()).spawn(work).unwrap();
    Box::new(Running { stop, thread: Some(thread) })
}

pub const CAMERA_FPS: u32 = 30;
const CAMERA_LOOP: u64 = 30;
const SCREEN_LOOP: u64 = 48;
const SCREEN_HZ: u64 = 5;

/// En, boy.
fn size(kind: Kind) -> (usize, usize) {
    match kind {
        Kind::Camera => (1280, 720),
        Kind::Screen => (1920, 1080),
    }
}

/// Oda ve kıpırdayan bir baş; algılayıcı gürültüsüyle gerçek kameraya yakın sıkışır.
fn camera_picture(step: u64) -> Vec<u8> {
    let (w, h) = size(Kind::Camera);
    let mut dice = Dice(77 + step);
    let angle = step as f64 / CAMERA_LOOP as f64 * std::f64::consts::TAU;
    let (cx, cy) = (640.0 + 70.0 * angle.sin(), 380.0 + 18.0 * (2.0 * angle).sin());
    let mut out = Vec::with_capacity(w * h * 3 / 2);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f64, y as f64);
            let (dx, dy) = ((fx - cx) / 170.0, (fy - cy) / 240.0);
            let light = if dx * dx + dy * dy < 1.0 {
                let (hx, hy) = (fx - cx, fy - cy);
                150.0 + 25.0 * (hx / 23.0).sin() * (hy / 31.0).cos() + 12.0 * ((hx + 2.0 * hy) / 5.0).sin() - 30.0 * dx
            } else {
                90.0 + 30.0 * (fx / 210.0).sin() + if (x / 160 + y / 90) % 2 == 0 { 14.0 } else { 0.0 } + 6.0 * ((fx * 1.7 + fy) / 9.0).sin()
            };
            out.push((light + dice.between(-2.5, 2.5)).clamp(16.0, 235.0) as u8);
        }
    }
    out.resize(w * h, 0);
    for y in 0..h / 2 {
        for x in 0..w / 2 {
            let (dx, dy) = ((2.0 * x as f64 - cx) / 170.0, (2.0 * y as f64 - cy) / 240.0);
            out.extend_from_slice(if dx * dx + dy * dy < 1.0 { &[112, 150] } else { &[132, 122] });
        }
    }
    out
}

/// Yazı dolu sayfa: harf boyu 7x12 benek. Üç saniyede bir sayfa değişir, arada satır yazılır.
fn screen_picture(step: u64) -> Vec<u8> {
    let (w, h) = size(Kind::Screen);
    let (page, typed) = (step / 16, step % 16);
    let mut out = vec![235u8; w * h];
    let mut put = |column: usize, row: usize, glyph: u64| {
        let (left, top) = (40 + column * 10, 90 + row * 20);
        for y in 0..12 {
            for x in 0..7 {
                let bit = (glyph >> ((y / 2) * 4 + x / 2)) & 1 == 1;
                if bit && top + y < h && left + x < w {
                    out[(top + y) * w + left + x] = 30;
                }
            }
        }
    };
    let mut dice = Dice(1234 + page * 101);
    for row in 0..48 {
        let columns = dice.between(60.0, 180.0) as usize;
        for column in 0..columns {
            let glyph = (dice.roll() * (1u64 << 40) as f64) as u64;
            let shown = row != 47 || column < typed as usize * 3;
            if shown && dice.roll() > 0.16 {
                put(column, row, glyph);
            }
        }
    }
    out.resize(w * h * 3 / 2, 128);
    out
}

type Raws = Vec<Vec<u8>>;

fn pictures(kind: Kind) -> &'static Raws {
    static CAMERA: OnceLock<Raws> = OnceLock::new();
    static SCREEN: OnceLock<Raws> = OnceLock::new();
    match kind {
        Kind::Camera => CAMERA.get_or_init(|| (0..CAMERA_LOOP).map(camera_picture).collect()),
        Kind::Screen => SCREEN.get_or_init(|| (0..SCREEN_LOOP).map(screen_picture).collect()),
    }
}

const BITS: usize = 16;

/// Karenin sırası üst kenara siyah-beyaz bloklarla yazılır; karşıda okunup gecikme bulunur.
pub fn picture(kind: Kind, count: u64) -> Frame {
    let (w, h) = size(kind);
    let all = pictures(kind);
    // Kamera döngüsü ileri geri oynar: başa atlama her saniye sahne değişimi sayılırdı.
    let (n, turn) = (all.len() as u64, 2 * all.len() as u64 - 2);
    let at = if kind == Kind::Camera { (count % turn).min(turn - count % turn) } else {
        // Satır yazılır, sayfa sekiz saniyede bir değişir: okunan bir belge gibi.
        (count / 40 * 16 + count % 16) % n
    };
    let mut data = all[at as usize].clone();
    let block = w / 32;
    for row in 0..block {
        for bit in 0..BITS {
            let light = if count >> bit & 1 == 1 { 225 } else { 25 };
            data[row * w + (bit + 1) * block..][..block].fill(light);
        }
        data[row * w..][..block].fill(225);
        data[row * w + (BITS + 1) * block..][..block].fill(25);
    }
    Frame::from_raw(Raw::Nv12, &data, w as u32, h as u32).unwrap()
}

/// Kareye yazılmış sıra; bloklar okunamıyorsa None.
pub fn stamp(frame: &Frame) -> Option<u64> {
    let (luma, _, _) = frame.planes();
    let (w, stride) = (frame.width() as usize, frame.width() as usize);
    let block = w as f64 / 32.0;
    let read = |n: usize| {
        let (x, y) = (((n as f64 + 0.5) * block) as usize, (block / 2.0) as usize);
        (luma[y * stride + x] as u32 + luma[y * stride + x - 1] as u32) / 2
    };
    if read(0) < 160 || read(BITS + 1) > 95 {
        return None;
    }
    let mut count = 0;
    for bit in 0..BITS {
        match read(bit + 1) {
            0..=100 => {}
            150.. => count |= 1 << bit,
            _ => return None,
        }
    }
    Some(count)
}

/// Parlaklıkta özgün kareye benzerlik (dB); üst şerit sayılmaz.
pub fn likeness(kind: Kind, count: u64, seen: &Frame) -> f64 {
    let original = picture(kind, count);
    let (w, h) = (original.width() as usize, original.height() as usize);
    let (sw, sh) = (seen.width() as usize, seen.height() as usize);
    let (a, b) = (original.planes().0, seen.planes().0);
    // Birkaç satırı kırpılmış kare esnetilirse yazılar kayar ve temiz görüntü bozuk sayılır.
    let tall = if h.abs_diff(sh * w / sw) < 16 { sw as f32 / w as f32 } else { sh as f32 / h as f32 };
    let (mut sum, mut n) = (0.0, 0u32);
    for y in (w / 16..h).step_by(3) {
        let v = ((y as f32 + 0.5) * tall - 0.5).clamp(0.0, (sh - 1) as f32);
        let (top, down) = (v as usize, (v as usize + 1).min(sh - 1));
        for x in (0..w).step_by(3) {
            let u = ((x as f32 + 0.5) * sw as f32 / w as f32 - 0.5).clamp(0.0, (sw - 1) as f32);
            let (left, right) = (u as usize, (u as usize + 1).min(sw - 1));
            let line = |row: usize| b[row * sw + left] as f32 * (1.0 - u.fract()) + b[row * sw + right] as f32 * u.fract();
            let value = line(top) * (1.0 - v.fract()) + line(down) * v.fract();
            sum += (a[y * w + x] as f32 - value).powi(2) as f64;
            n += 1;
        }
    }
    10.0 * (255.0 * 255.0 / (sum / n as f64).max(0.01)).log10()
}

/// Gönderilenlerin kaydı: karşıda görülen karenin ne zaman çıktığı buradan bulunur.
#[derive(Default)]
pub struct Log {
    pub voice_from: Mutex<Option<Instant>>,
    sent: [Mutex<VecDeque<(u64, Instant)>>; 2],
}

impl Log {
    fn note(&self, kind: Kind, count: u64) {
        let mut sent = self.sent[kind as usize].lock().unwrap();
        sent.push_back((count & 0xffff, Instant::now()));
        if sent.len() > 1200 {
            sent.pop_front();
        }
    }

    pub fn sent_at(&self, kind: Kind, count: u64) -> Option<Instant> {
        self.sent[kind as usize].lock().unwrap().iter().rev().find(|(c, _)| *c == count).map(|(_, at)| *at)
    }
}

pub struct Synthetic {
    pub speaker: usize,
    pub log: Arc<Log>,
}

impl Devices for Synthetic {
    fn open_audio(&self, factory: &PeerConnectionFactory) -> Result<Audio, String> {
        let source = NativeAudioSource::new(AudioSourceOptions::default(), RATE as u32, 1, 0);
        let track = factory.create_audio_track("ses", source.clone());
        let (voice, log) = (speech(self.speaker), self.log.clone());
        let handle = tokio::runtime::Handle::current();
        let guard = every(Duration::from_millis(10), move |step, begun| {
            if step == 0 {
                *log.voice_from.lock().unwrap() = Some(begun);
            }
            let at = step as usize * CHUNK % voice.len();
            let data = voice[at..at + CHUNK].to_vec();
            let frame = AudioFrame { data: data.into(), sample_rate: RATE as u32, num_channels: 1, samples_per_channel: CHUNK as u32 };
            let _ = handle.block_on(source.capture_frame(&frame));
        });
        Ok(Audio { track, microphone: true, guard })
    }

    fn start_camera(&self, _: Option<String>, sink: Sink) -> Result<Guard, String> {
        pictures(Kind::Camera);
        let log = self.log.clone();
        Ok(every(Duration::from_secs(1) / CAMERA_FPS, move |step, _| {
            let frame = picture(Kind::Camera, step);
            log.note(Kind::Camera, step);
            sink.push(frame);
        }))
    }

    fn start_screen(&self, _: Option<String>, sink: Sink) -> Result<Guard, String> {
        pictures(Kind::Screen);
        let log = self.log.clone();
        let mut shown: Option<(u64, Frame)> = None;
        Ok(every(Duration::from_millis(66), move |step, _| {
            let count = step * 66 * SCREEN_HZ / 1000;
            if shown.as_ref().is_none_or(|(c, _)| *c != count) {
                shown = Some((count, picture(Kind::Screen, count)));
                log.note(Kind::Screen, count);
            }
            sink.push(shown.as_ref().unwrap().1.clone());
        }))
    }
}
