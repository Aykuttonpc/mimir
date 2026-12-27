//! Alınan ses ve görüntünün çözümlemesi ile bağlantı sayaçları.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use libwebrtc::audio_stream::native::NativeAudioStream;
use libwebrtc::stats::RtcStats;

use crate::hub::{Hub, Kind};
use crate::sources::{likeness, speech, stamp, Log, CHUNK, OWN_THREAD, RATE};

const BANDS: [f64; 12] = [150., 250., 400., 600., 850., 1150., 1500., 1900., 2400., 3000., 4000., 5500.];
type Shape = [f32; 12];

/// 20 ms'lik pencerenin bant enerjileri (dB).
fn shape(window: &[i16]) -> Shape {
    std::array::from_fn(|n| {
        let turn = 2.0 * (std::f64::consts::TAU * BANDS[n] / RATE as f64).cos();
        let (mut a, mut b) = (0.0, 0.0);
        for (i, v) in window.iter().enumerate() {
            let hann = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / window.len() as f64).cos();
            (a, b) = (*v as f64 * hann + turn * a - b, a);
        }
        let power = (a * a + b * b - turn * a * b) / (window.len() * window.len()) as f64;
        (10.0 * (power + 1.0).log10()) as f32
    })
}

fn shapes(samples: &[i16]) -> Vec<Shape> {
    let mut out = vec![[0.0; 12]];
    out.extend(samples.windows(2 * CHUNK).step_by(CHUNK).map(shape));
    out
}

fn loudness(shape: &Shape) -> f32 {
    shape.iter().sum::<f32>() / 12.0
}

fn apart(a: &Shape, b: &Shape) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs().min(30.0)).sum::<f32>() / 12.0
}

/// Karşıdan gelen sesi ve görüntüyü kaydeden iş parçacıkları.
pub struct Watcher {
    stop: Arc<AtomicBool>,
    pub heard: Arc<Mutex<Vec<(Instant, Vec<i16>)>>>,
    pub seen: Arc<Mutex<Vec<Seen>>>,
}

#[derive(Clone, Copy)]
pub struct Seen {
    pub kind: Kind,
    pub at: Instant,
    pub count: Option<u64>,
    pub late_ms: Option<f64>,
    pub likeness: Option<f64>,
}

fn aside(work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().name(OWN_THREAD.into()).spawn(work).unwrap();
}

impl Watcher {
    /// `place`teki kişinin `from` oturumundan aldıkları. Yeniden bağlanınca yeni izi bulur.
    pub fn new(place: String, hub: Arc<Hub>, from: String, log: Arc<Log>) -> Self {
        let watcher = Self { stop: Arc::default(), heard: Arc::default(), seen: Arc::default() };
        let (stop, heard, whom) = (watcher.stop.clone(), watcher.heard.clone(), from.clone());
        aside(move || {
            let mut known = 0usize;
            while !stop.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(20));
                let Some(link) = crate::link::of(&place).into_iter().rfind(|l| l.session == whom) else { continue };
                let address = Arc::as_ptr(&link) as usize;
                if address == known {
                    continue;
                }
                let Some(track) = crate::link::voice(&link) else { continue };
                known = address;
                let (stop, heard) = (stop.clone(), heard.clone());
                let owner = Arc::downgrade(&link);
                aside(move || {
                    let mut frames = NativeAudioStream::new(track, RATE as i32, 1);
                    let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
                    while !stop.load(Ordering::Acquire) && owner.strong_count() > 0 {
                        let next = runtime.block_on(async { tokio::time::timeout(Duration::from_millis(200), frames.next()).await });
                        match next {
                            Ok(Some(frame)) => heard.lock().unwrap().push((Instant::now(), frame.data.to_vec())),
                            Ok(None) => return,
                            Err(_) => {}
                        }
                    }
                });
            }
        });
        for kind in [Kind::Camera, Kind::Screen] {
            let (stop, seen, hub, log, key) =
                (watcher.stop.clone(), watcher.seen.clone(), hub.clone(), log.clone(), (from.clone(), kind));
            aside(move || {
                let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
                let (mut last, mut frames) = (0, 0u32);
                while !stop.load(Ordering::Acquire) {
                    let Some((seq, frame)) = runtime.block_on(hub.next(&key, last, Duration::from_millis(200))) else { continue };
                    let at = Instant::now();
                    last = seq;
                    frames += 1;
                    let count = stamp(&frame);
                    let late_ms = count.and_then(|c| log.sent_at(kind, c)).map(|sent| (at - sent).as_secs_f64() * 1000.0);
                    // Karşılaştırma pahalı; örneklenir.
                    let likeness = count.filter(|_| frames % if kind == Kind::Camera { 20 } else { 5 } == 0).map(|c| likeness(kind, c, &frame));
                    seen.lock().unwrap().push(Seen { kind, at, count, late_ms, likeness });
                }
            });
        }
        watcher
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

#[derive(Debug, Clone, Default)]
pub struct Voice {
    pub first: Option<Instant>,
    pub late_p50: f64,
    pub late_p95: f64,
    /// Özgün konuşmadan ortalama uzaklık (dB); küçük iyidir.
    pub damage: f64,
    /// Konuşma varken yarısından çoğu yitmiş 10 ms'lik parçaların yüzdesi.
    pub holes: f64,
    pub longest_ms: f64,
}

fn percentile(mut values: Vec<f64>, at: f64) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(((values.len() as f64 - 1.0) * at).round().max(0.0) as usize).copied().unwrap_or(0.0)
}

/// Duyulanı özgün konuşmayla hizalar: her yarım saniyede en iyi oturan gecikme aranır.
pub fn voice(watcher: &Watcher, speaker: usize, log: &Log, from: Instant, to: Instant) -> Voice {
    let heard: Vec<_> = watcher.heard.lock().unwrap().iter().filter(|(at, _)| *at >= from && *at < to).cloned().collect();
    let Some(begun) = *log.voice_from.lock().unwrap() else { return Voice::default() };
    static KNOWN: Mutex<Option<HashMap<usize, Arc<Vec<Shape>>>>> = Mutex::new(None);
    let original = KNOWN.lock().unwrap().get_or_insert_default().entry(speaker).or_insert_with(|| Arc::new(shapes(&speech(speaker)))).clone();
    let samples: Vec<i16> = heard.iter().flat_map(|(_, s)| s.iter().copied()).collect();
    let got = shapes(&samples);
    let mut out = Voice::default();
    let (mut lates, mut damage, mut active, mut lost, mut run, mut previous) = (Vec::new(), 0.0, 0u32, 0u32, 0u32, None);
    let timed: Vec<(Instant, &Shape)> = heard.iter().map(|(at, _)| *at).zip(&got).collect();
    for piece in timed.chunks(50) {
        let when = |at: Instant| ((at - begun).as_secs_f64() * 100.0) as i64;
        let reference = |i: i64| (i >= 0).then(|| &original[i as usize % original.len()]);
        let score = |late: i64| -> f64 {
            let parts = piece.iter().filter_map(|(at, s)| reference(when(*at) - late).map(|r| apart(s, r) as f64));
            let (n, sum) = parts.fold((0, 0.0), |(n, sum), v| (n + 1, sum + v));
            if n == 0 { f64::MAX } else { sum / n as f64 }
        };
        let (late, _) = (0..200).map(|late| (late, score(late))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        // Oturmayan parçada (kopukluk) gecikme anlamsız; son bilinen kullanılır.
        let fits = score(late) < 7.0;
        if fits {
            lates.push(late as f64 * 10.0);
            previous = Some(late);
        }
        let late = previous.unwrap_or(late);
        for (at, s) in piece {
            let Some(r) = reference(when(*at) - late) else { continue };
            // Ses gerdirilince bir iki parça kayabilir; komşuların en yakını sayılır.
            let near = (-2..=2).filter_map(|n| reference(when(*at) - late + n)).map(|r| apart(s, r)).fold(f32::MAX, f32::min);
            if loudness(r) < 12.0 {
                continue;
            }
            active += 1;
            damage += near as f64;
            if loudness(s) < loudness(r) - 9.0 {
                lost += 1;
                run += 1;
                out.longest_ms = out.longest_ms.max(run as f64 * 10.0);
            } else {
                run = 0;
                if fits && out.first.is_none() {
                    out.first = Some(*at);
                }
            }
        }
    }
    // Hiç ses gelmeyen aralık da kopukluktur.
    for pair in heard.windows(2) {
        let gap = (pair[1].0 - pair[0].0).as_secs_f64() * 1000.0;
        if gap > 60.0 {
            out.longest_ms = out.longest_ms.max(gap);
        }
    }
    out.late_p50 = percentile(lates.clone(), 0.5);
    out.late_p95 = percentile(lates, 0.95);
    out.damage = damage / active.max(1) as f64;
    out.holes = lost as f64 * 100.0 / active.max(1) as f64;
    out
}

#[derive(Debug, Clone, Default)]
pub struct Picture {
    pub first: Option<Instant>,
    pub fps: f64,
    pub late_p50: f64,
    pub late_p95: f64,
    pub likeness: f64,
    pub longest_ms: f64,
    /// 300 ms'yi aşan beklemelerin toplam yüzdesi.
    pub stuck: f64,
}

pub fn view(watcher: &Watcher, kind: Kind, from: Instant, to: Instant) -> Picture {
    let seen: Vec<Seen> = watcher.seen.lock().unwrap().iter().filter(|s| s.kind == kind && s.at >= from && s.at < to).copied().collect();
    let length = (to - from).as_secs_f64();
    let mut out = Picture { first: seen.iter().find(|s| s.count.is_some()).map(|s| s.at), ..Default::default() };
    let mut edges = vec![from];
    edges.extend(seen.iter().map(|s| s.at));
    edges.push(to);
    let gaps: Vec<f64> = edges.windows(2).map(|p| (p[1] - p[0]).as_secs_f64() * 1000.0).collect();
    out.longest_ms = gaps.iter().copied().fold(0.0, f64::max);
    out.stuck = gaps.iter().filter(|g| **g > 300.0).sum::<f64>() / 10.0 / length;
    out.fps = seen.len() as f64 / length;
    // Ekranda aynı kare yinelenir; gecikme yalnızca içeriğin ilk görünüşünden ölçülür.
    let mut last = None;
    let lates: Vec<f64> = seen.iter().filter(|s| std::mem::replace(&mut last, s.count) != s.count).filter_map(|s| s.late_ms).collect();
    out.late_p50 = percentile(lates.clone(), 0.5);
    out.late_p95 = percentile(lates, 0.95);
    let likes: Vec<f64> = seen.iter().filter_map(|s| s.likeness).collect();
    out.likeness = percentile(likes, 0.5);
    out
}

/// Bir bağlantının o ana dek biriken sayaçları.
#[derive(Debug, Clone, Default)]
pub struct Counters {
    pub samples: f64,
    pub concealed: f64,
    pub silent: f64,
    pub buffer: f64,
    pub emitted: f64,
    pub fec: f64,
    pub voice_received: f64,
    pub voice_lost: f64,
    pub voice_sent_bytes: f64,
    /// Kamera ve ekran sırasıyla: çözülen kare, qp, donma süresi, gelen bayt, NACK, PLI.
    pub video: [[f64; 6]; 2],
    pub height: [f64; 2],
    pub sent_bytes: f64,
    pub encode_time: f64,
    /// Kameranın kısıldığı süreler: işlemci, bant.
    pub limited: [f64; 2],
    pub target: f64,
    pub available: f64,
    pub round_trip: f64,
    pub route: String,
    pub voice_format: String,
}

pub fn counters(stats: Vec<RtcStats>) -> Counters {
    let mut out = Counters::default();
    let mut kinds = HashMap::new();
    let mut pair = String::new();
    for entry in stats {
        match entry {
            RtcStats::InboundRtp(s) if s.stream.kind == "audio" => {
                let i = &s.inbound;
                (out.samples, out.concealed, out.silent) = (i.total_samples_received as f64, i.concealed_samples as f64, i.silent_concealed_samples as f64);
                (out.buffer, out.emitted, out.fec) = (i.jitter_buffer_delay, i.jitter_buffer_emitted_count as f64, i.fec_packets_received as f64);
                (out.voice_received, out.voice_lost) = (s.received.packets_received as f64, s.received.packets_lost as f64);
            }
            RtcStats::InboundRtp(s) => {
                let (i, n) = (&s.inbound, usize::from(s.inbound.mid != "1"));
                out.video[n] = [i.frames_decoded as f64, i.qp_sum as f64, i.total_freeze_duration, i.bytes_received as f64, i.nack_count as f64, i.pli_count as f64];
                out.height[n] = i.frame_height as f64;
            }
            RtcStats::OutboundRtp(s) if s.stream.kind == "audio" => out.voice_sent_bytes = (s.sent.bytes_sent + s.outbound.header_bytes_sent) as f64,
            RtcStats::OutboundRtp(s) => {
                out.encode_time += s.outbound.total_encode_time;
                if s.outbound.mid == "1" {
                    let spent = |why: &str| s.outbound.quality_limitation_durations.get(why).copied().unwrap_or(0.0);
                    out.limited = [spent("cpu"), spent("bandwidth")];
                    out.target = s.outbound.target_bitrate;
                }
            }
            RtcStats::LocalCandidate(s) => {
                kinds.insert(s.rtc.id, s.local_candidate.candidate_type.map(|k| format!("{k:?}").to_lowercase()).unwrap_or_default());
            }
            RtcStats::CandidatePair(s) if s.candidate_pair.nominated => {
                let p = &s.candidate_pair;
                // Sayaca IP ve UDP başlığı girmez; hattaki gerçek yük için paket başına 28 bayt eklenir.
                out.sent_bytes = p.bytes_sent as f64 + 28.0 * p.packets_sent as f64;
                (out.available, out.round_trip) = (p.available_outgoing_bitrate, p.current_round_trip_time * 1000.0);
                pair = p.local_candidate_id.clone();
            }
            RtcStats::Codec(s) if s.codec.mime_type.eq_ignore_ascii_case("audio/opus") => out.voice_format = s.codec.sdp_fmtp_line,
            _ => {}
        }
    }
    out.route = kinds.remove(&pair).unwrap_or_default();
    out
}

/// O ağdaki iş parçacıklarının harcadığı işlemci süresi (saniye); üretim yükü hariç.
pub fn processor(place: &str) -> f64 {
    let mut ticks = 0u64;
    for task in std::fs::read_dir("/proc/self/task").into_iter().flatten().flatten() {
        let path = task.path();
        let Ok(space) = std::fs::read_link(path.join("ns/net")) else { continue };
        if space.to_string_lossy() != place {
            continue;
        }
        let Ok(stat) = std::fs::read_to_string(path.join("stat")) else { continue };
        let Some((name, rest)) = stat.rsplit_once(") ") else { continue };
        if name.ends_with(OWN_THREAD) {
            continue;
        }
        let fields: Vec<&str> = rest.split(' ').collect();
        ticks += fields[11].parse::<u64>().unwrap_or(0) + fields[12].parse::<u64>().unwrap_or(0);
    }
    ticks as f64 / 100.0
}

pub fn memory_mb() -> f64 {
    let text = std::fs::read_to_string("/proc/self/statm").unwrap();
    text.split(' ').nth(1).unwrap().parse::<f64>().unwrap() * 4096.0 / 1e6
}
