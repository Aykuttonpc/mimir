//! Oda sesi. Linux paketindeki pencere motoru ses çalamaz; notalar doğrudan ses sunucusuna yazılır.

use std::f32::consts::TAU;
use std::ffi::{c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};

use libloading::{Library, Symbol};

const RATE: usize = 44_100;
const SAMPLE_S16LE: c_int = 3;
const STREAM_PLAYBACK: c_int = 1;

static PLAYING: AtomicBool = AtomicBool::new(false);

#[repr(C)]
struct Spec {
    format: c_int,
    rate: u32,
    channels: u8,
}

type New = unsafe extern "C" fn(
    *const c_char, *const c_char, c_int, *const c_char, *const c_char, *const Spec, *const c_void, *const c_void, *mut c_int,
) -> *mut c_void;
type Write = unsafe extern "C" fn(*mut c_void, *const c_void, usize, *mut c_int) -> c_int;
type Drain = unsafe extern "C" fn(*mut c_void, *mut c_int) -> c_int;
type Free = unsafe extern "C" fn(*mut c_void);

/// Odak başlarken yükselen, mola başlarken alçalan üç nota, iki kez.
fn notes(focus: bool, volume: f32) -> Vec<u8> {
    let scale = if focus { [523.0, 659.0, 784.0] } else { [784.0, 659.0, 523.0] };
    let mut mix = vec![0f32; RATE * 2];
    for i in 0..6 {
        let start = i * RATE / 5 + if i > 2 { RATE * 2 / 5 } else { 0 };
        for n in 0..RATE / 2 {
            let t = n as f32 / RATE as f32;
            // Baştaki kısa yükseliş hoparlörde çıt sesini önler.
            let fade = (t / 0.005).min(1.0) * 0.004f32.powf(t / 0.5);
            mix[start + n] += volume * fade * (TAU * scale[i % 3] * t).sin();
        }
    }
    mix.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).to_le_bytes()).collect()
}

fn write_out(sound: &[u8]) -> Result<(), String> {
    let failed = |what: &str| Err(format!("ses çalınamadı: {what}"));
    // SAFETY: imzalar pulse/simple.h ile aynı; bağlantı her yolda bir kez kapatılır.
    unsafe {
        let lib = Library::new("libpulse-simple.so.0").map_err(|e| e.to_string())?;
        let open: Symbol<New> = lib.get(b"pa_simple_new\0").map_err(|e| e.to_string())?;
        let write: Symbol<Write> = lib.get(b"pa_simple_write\0").map_err(|e| e.to_string())?;
        let drain: Symbol<Drain> = lib.get(b"pa_simple_drain\0").map_err(|e| e.to_string())?;
        let free: Symbol<Free> = lib.get(b"pa_simple_free\0").map_err(|e| e.to_string())?;
        let spec = Spec { format: SAMPLE_S16LE, rate: RATE as u32, channels: 1 };
        let stream = open(
            null(), c"Mimir".as_ptr(), STREAM_PLAYBACK, null(), c"Oda".as_ptr(), &spec, null(), null(), null_mut(),
        );
        if stream.is_null() {
            return failed("ses sunucusu yok");
        }
        let written = write(stream, sound.as_ptr().cast(), sound.len(), null_mut()) == 0
            && drain(stream, null_mut()) == 0;
        free(stream);
        if written { Ok(()) } else { failed("yazma") }
    }
}

/// Bitene kadar bekler. Çalan varken gelen istek atlanır; turlar hızla geçilince sesler üst üste binmez.
pub fn play(focus: bool) -> Result<(), String> {
    play_at(focus, 0.25)
}

fn play_at(focus: bool, volume: f32) -> Result<(), String> {
    if PLAYING.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    let result = write_out(&notes(focus, volume));
    PLAYING.store(false, Ordering::Release);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notalar_duyulur_ve_sessizlikle_biter() {
        let samples: Vec<i16> = notes(true, 0.25).chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!((5_000..20_000).contains(&peak), "{peak}");
        assert_eq!(samples[0], 0);
        assert!(samples[samples.len() - 100..].iter().all(|s| s.unsigned_abs() < 200));
        assert_ne!(notes(true, 0.25), notes(false, 0.25));
    }

    /// Ses sunucusu ister; sıfır ses düzeyiyle çalar, duyulmaz.
    #[test]
    #[ignore]
    fn ses_sunucusuna_yazar() {
        play_at(true, 0.0).unwrap();
    }
}
