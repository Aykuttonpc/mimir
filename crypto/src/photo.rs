//! Fotoğrafın şifrelenmesi ve mesaj gövdesindeki tanımı (ADR-031).
//!
//! Gövde düz bir dizgedir: onu taşıyan zarfın (birebir, grup) biçimine bağlı değildir.
//! Buradaki her girdi, şifre çözülmüş olsa bile, karşı taraftan gelir ve denetlenir.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use sha2::{Digest, Sha256};
use vodozemac::{base64_decode, base64_encode};

use crate::CryptoError;

/// Fotoğraf eki tanımayan sürümler gövdeyi olduğu gibi gösterir; ilk satır onlar içindir.
const FALLBACK: &str = "Fotoğraf (görmek için Mimir'i güncelle)";
const MARK: &str = "\nmimir-foto:";
const VERSION: &str = "1:";
const LABEL: &[u8] = b"mimir-foto:1";

pub const MAX_PHOTO_SIDE: u32 = 2048;
pub const MAX_PHOTO_BYTES: usize = 2 * 1024 * 1024;
const NONCE: usize = 24;
const TAG: usize = 16;
/// Olağan aşamalı JPEG on kadar tarama taşır; binlercesi açan cihazı dakikalarca oyalar.
const MAX_SCANS: u32 = 32;
/// kimlik 16, anahtar 32, özet 32, boyut 4, en 2, boy 2
const NOTE: usize = 88;

/// Mesajın taşıdığı fotoğraf tanımı.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PhotoNote {
    /// Sunucunun verdiği dosya kimliği (UUID). Yükleme bitene kadar sıfırdır.
    pub id: String,
    pub key: Vec<u8>,
    /// Şifreli baytların SHA-256 özeti.
    pub digest: Vec<u8>,
    /// Açık fotoğrafın bayt sayısı.
    pub size: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SealedPhoto {
    pub note: PhotoNote,
    /// Sunucuya yüklenecek şifreli baytlar.
    pub data: Vec<u8>,
    /// Üst bilgisi (konum, çekim zamanı) atılmış fotoğraf; cihazda bu saklanır.
    pub photo: Vec<u8>,
}

/// Mesaj gövdesinin ne olduğu.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum BodyKind {
    Text,
    Photo { note: PhotoNote },
    /// Bu sürümün tanımadığı ya da bozuk ek.
    Unknown,
}

/// Fotoğrafı yeni ve tek kullanımlık bir anahtarla şifreler.
#[uniffi::export]
pub fn seal_photo(jpeg: Vec<u8>) -> Result<SealedPhoto, CryptoError> {
    let (photo, width, height) = clean(&jpeg).ok_or(CryptoError::InvalidPhoto)?;
    if photo.len() > MAX_PHOTO_BYTES {
        return Err(CryptoError::InvalidPhoto);
    }
    let mut key = [0u8; 32];
    let mut nonce = [0u8; NONCE];
    getrandom::fill(&mut key).map_err(|_| CryptoError::EncryptionFailed)?;
    getrandom::fill(&mut nonce).map_err(|_| CryptoError::EncryptionFailed)?;
    let body = XChaCha20Poly1305::new(&Key::from(key))
        .encrypt(&XNonce::from(nonce), Payload { msg: &photo, aad: LABEL })
        .map_err(|_| CryptoError::EncryptionFailed)?;
    let data = [nonce.as_slice(), &body].concat();
    let note = PhotoNote {
        id: format_id(&[0; 16]),
        key: key.to_vec(),
        digest: Sha256::digest(&data).to_vec(),
        size: photo.len() as u32,
        width,
        height,
    };
    Ok(SealedPhoto { note, data, photo })
}

/// İndirilen baytları çözer. Özet, aynı şifreli verinin başka bir anahtarla başka bir
/// fotoğrafa açılmasını engeller; boyutlar açma bombasını görüntü açılmadan durdurur.
#[uniffi::export]
pub fn open_photo(note: PhotoNote, data: Vec<u8>) -> Result<Vec<u8>, CryptoError> {
    let expected = note.size as usize + NONCE + TAG;
    if !fits(&note) || data.len() != expected || Sha256::digest(&data).as_slice() != note.digest {
        return Err(CryptoError::InvalidPhoto);
    }
    let key: [u8; 32] = note.key.as_slice().try_into().map_err(|_| CryptoError::InvalidPhoto)?;
    let (nonce, body) = data.split_at(NONCE);
    let nonce: [u8; NONCE] = nonce.try_into().map_err(|_| CryptoError::InvalidPhoto)?;
    let photo = XChaCha20Poly1305::new(&Key::from(key))
        .decrypt(&XNonce::from(nonce), Payload { msg: body, aad: LABEL })
        .map_err(|_| CryptoError::DecryptionFailed)?;
    match clean(&photo) {
        Some((_, width, height)) if (width, height) == (note.width, note.height) => Ok(photo),
        _ => Err(CryptoError::InvalidPhoto),
    }
}

/// Fotoğrafı anlatan mesaj gövdesi.
#[uniffi::export]
pub fn photo_body(note: PhotoNote) -> Result<String, CryptoError> {
    let id = parse_id(&note.id).ok_or(CryptoError::InvalidPhoto)?;
    if !fits(&note) || note.key.len() != 32 || note.digest.len() != 32 {
        return Err(CryptoError::InvalidPhoto);
    }
    let mut bytes = Vec::with_capacity(NOTE);
    bytes.extend_from_slice(&id);
    bytes.extend_from_slice(&note.key);
    bytes.extend_from_slice(&note.digest);
    bytes.extend_from_slice(&note.size.to_be_bytes());
    bytes.extend_from_slice(&(note.width as u16).to_be_bytes());
    bytes.extend_from_slice(&(note.height as u16).to_be_bytes());
    Ok(format!("{FALLBACK}{MARK}{VERSION}{}", base64_encode(bytes)))
}

#[uniffi::export]
pub fn body_kind(body: String) -> BodyKind {
    let Some(rest) = body.strip_prefix(FALLBACK).and_then(|r| r.strip_prefix(MARK)) else {
        return BodyKind::Text;
    };
    match rest.strip_prefix(VERSION).and_then(parse_note) {
        Some(note) => BodyKind::Photo { note },
        None => BodyKind::Unknown,
    }
}

/// Elle yazılan metnin gövdesi: ek gibi görünen metin, ek sayılmayacak hâle getirilir.
#[uniffi::export]
pub fn text_body(text: String) -> String {
    match body_kind(text.clone()) {
        BodyKind::Text => text,
        _ => format!(" {text}"),
    }
}

/// Sohbet listesinde ve benzeri tek satırlık yerlerde gösterilecek metin.
#[uniffi::export]
pub fn body_preview(body: String) -> String {
    match body_kind(body.clone()) {
        BodyKind::Text => body,
        BodyKind::Photo { .. } => "Fotoğraf".to_owned(),
        BodyKind::Unknown => "Bu mesajı görmek için Mimir'i güncelle.".to_owned(),
    }
}

fn parse_note(text: &str) -> Option<PhotoNote> {
    let bytes = base64_decode(text).ok()?;
    // Aynı tanımın tek bir yazılışı olsun.
    if bytes.len() != NOTE || base64_encode(&bytes) != text {
        return None;
    }
    let number = |at: usize, len: usize| bytes[at..at + len].iter().fold(0u32, |n, b| (n << 8) | u32::from(*b));
    let note = PhotoNote {
        id: format_id(&bytes[..16]),
        key: bytes[16..48].to_vec(),
        digest: bytes[48..80].to_vec(),
        size: number(80, 4),
        width: number(84, 2),
        height: number(86, 2),
    };
    fits(&note).then_some(note)
}

fn fits(note: &PhotoNote) -> bool {
    (1..=MAX_PHOTO_SIDE).contains(&note.width)
        && (1..=MAX_PHOTO_SIDE).contains(&note.height)
        && note.size > 0
        && note.size as usize <= MAX_PHOTO_BYTES
}

fn format_id(bytes: &[u8]) -> String {
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
}

fn parse_id(id: &str) -> Option<[u8; 16]> {
    let hex: Vec<u32> = id.chars().filter(|c| *c != '-').map(|c| c.to_digit(16)).collect::<Option<_>>()?;
    let bytes: Vec<u8> = hex.chunks(2).map(|p| p.iter().fold(0, |n, d| n * 16 + *d as u8)).collect();
    let bytes: [u8; 16] = (hex.len() == 32).then_some(bytes)?.try_into().ok()?;
    (format_id(&bytes) == id.to_ascii_lowercase()).then_some(bytes)
}

/// JPEG'i baştan sona yürür: tek görüntü başlığı ister, boyutları okur, açıklama ve
/// üst bilgi parçalarını atar. Renk profili ve JFIF (APP0) kalır.
fn clean(jpeg: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    if !jpeg.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut out = Vec::with_capacity(jpeg.len());
    out.extend_from_slice(&jpeg[..2]);
    let mut at = 2;
    let mut size = None;
    let mut scans = 0;
    loop {
        if *jpeg.get(at)? != 0xFF {
            return None;
        }
        while *jpeg.get(at + 1)? == 0xFF {
            at += 1;
        }
        let marker = jpeg[at + 1];
        if marker == 0xD9 {
            out.extend_from_slice(&[0xFF, 0xD9]);
            let (width, height) = size.filter(|_| scans > 0)?;
            return Some((out, width, height));
        }
        let length = usize::from(u16::from_be_bytes([*jpeg.get(at + 2)?, *jpeg.get(at + 3)?]));
        let mut end = at + 2 + length;
        let segment = jpeg.get(at..end).filter(|_| length >= 2)?;
        match marker {
            0xC0..=0xC2 => {
                let side = |i: usize| Some(u32::from(u16::from_be_bytes([*segment.get(i)?, *segment.get(i + 1)?])));
                let (height, width) = (side(5)?, side(7)?);
                let sane = |n: u32| (1..=MAX_PHOTO_SIDE).contains(&n);
                if size.is_some() || !sane(width) || !sane(height) {
                    return None;
                }
                size = Some((width, height));
            }
            // Öteki kodlama türlerini cihazların hepsi açamaz; aralık dışı işaretler de bozukluktur.
            0xC3 | 0xC5..=0xCB | 0xCD..=0xCF | 0x00..=0xBF | 0xD0..=0xD8 | 0xDC => return None,
            0xDA => {
                scans += 1;
                if size.is_none() || scans > MAX_SCANS {
                    return None;
                }
                loop {
                    let next = end + jpeg.get(end..)?.iter().position(|b| *b == 0xFF)?;
                    match *jpeg.get(next + 1)? {
                        0x00 | 0xD0..=0xD7 => end = next + 2,
                        _ => {
                            end = next;
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
        let profile = marker == 0xE2 && segment[4..].starts_with(b"ICC_PROFILE");
        if profile || !matches!(marker, 0xE1..=0xED | 0xEF | 0xFE) {
            out.extend_from_slice(&jpeg[at..end]);
        }
        at = end;
    }
}
