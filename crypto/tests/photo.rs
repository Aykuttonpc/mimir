use mimir_crypto::{
    body_kind, body_preview, open_photo, photo_body, seal_photo, text_body, BodyKind, CryptoError, PhotoNote,
    MAX_PHOTO_BYTES,
};

const PLAIN: &[u8] = include_bytes!("veri/konumlu.jpg");
const PROGRESSIVE: &[u8] = include_bytes!("veri/asamali.jpg");
const ID: &str = "0b6c2a52-6a0e-4a37-9d6b-0c6f0f2f7a11";

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn note() -> PhotoNote {
    PhotoNote { id: ID.to_owned(), ..seal_photo(PLAIN.to_vec()).unwrap().note }
}

fn invalid<T: std::fmt::Debug>(result: Result<T, CryptoError>) {
    assert!(matches!(result, Err(CryptoError::InvalidPhoto)), "{result:?}");
}

#[test]
fn a_sealed_photo_opens_to_the_same_bytes() {
    for jpeg in [PLAIN, PROGRESSIVE] {
        let sealed = seal_photo(jpeg.to_vec()).unwrap();
        assert_eq!((sealed.note.width, sealed.note.height), (120, 80));
        assert_eq!(sealed.data.len(), sealed.photo.len() + 40);
        assert!(!contains(&sealed.data, &sealed.photo[..32]));
        assert_eq!(open_photo(sealed.note, sealed.data).unwrap(), sealed.photo);
    }
}

#[test]
fn location_camera_and_comments_are_dropped() {
    assert!(contains(PLAIN, b"Exif") && contains(PLAIN, b"GIZLI-KAMERA") && contains(PLAIN, b"GIZLI-NOT"));
    let photo = seal_photo(PLAIN.to_vec()).unwrap().photo;
    assert!(!contains(&photo, b"Exif") && !contains(&photo, b"GIZLI"));
}

#[test]
fn bytes_after_the_image_are_dropped() {
    let mut jpeg = PLAIN.to_vec();
    jpeg.extend_from_slice(b"GIZLI-EK");
    assert!(seal_photo(jpeg).unwrap().photo.ends_with(&[0xFF, 0xD9]));
}

#[test]
fn every_photo_has_its_own_key() {
    let (a, b) = (seal_photo(PLAIN.to_vec()).unwrap(), seal_photo(PLAIN.to_vec()).unwrap());
    assert_ne!(a.note.key, b.note.key);
    assert_ne!(a.data, b.data);
    invalid(open_photo(a.note, b.data));
}

#[test]
fn altered_ciphertext_is_refused() {
    let sealed = seal_photo(PLAIN.to_vec()).unwrap();
    for at in [0, 30, sealed.data.len() - 1] {
        let mut data = sealed.data.clone();
        data[at] ^= 1;
        invalid(open_photo(sealed.note.clone(), data));
    }
    invalid(open_photo(sealed.note.clone(), sealed.data[1..].to_vec()));
    invalid(open_photo(sealed.note.clone(), Vec::new()));

    let mut note = sealed.note;
    note.key[0] ^= 1;
    assert!(matches!(open_photo(note, sealed.data), Err(CryptoError::DecryptionFailed)));
}

#[test]
fn a_photo_larger_than_announced_is_refused() {
    let sealed = seal_photo(PLAIN.to_vec()).unwrap();
    invalid(open_photo(PhotoNote { width: 119, ..sealed.note.clone() }, sealed.data.clone()));
    invalid(open_photo(PhotoNote { size: u32::MAX, ..sealed.note }, sealed.data));
}

#[test]
fn only_bounded_jpeg_is_accepted() {
    invalid(seal_photo(Vec::new()));
    invalid(seal_photo(b"\x89PNG\r\n\x1a\n0000".to_vec()));
    invalid(seal_photo(PLAIN[..PLAIN.len() / 2].to_vec()));
    invalid(seal_photo([PLAIN, &vec![0; MAX_PHOTO_BYTES]].concat()[..].to_vec().split_off(1)));

    // Başlıkta dev boyut yazan küçük dosya: açma bombası.
    let frame = PLAIN.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    for at in [5, 7] {
        let mut bomb = PLAIN.to_vec();
        bomb[frame + at] = 0xFF;
        invalid(seal_photo(bomb));
    }
}

#[test]
fn an_image_with_endless_scans_is_refused() {
    let scan = PLAIN.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
    let mut jpeg = PLAIN[..PLAIN.len() - 2].to_vec();
    for _ in 0..40 {
        jpeg.extend_from_slice(&PLAIN[scan..PLAIN.len() - 2]);
    }
    jpeg.extend_from_slice(&[0xFF, 0xD9]);
    invalid(seal_photo(jpeg));
}

#[test]
fn damaged_images_never_panic() {
    for jpeg in [PLAIN, PROGRESSIVE] {
        for at in 0..jpeg.len() {
            let _ = seal_photo(jpeg[..at].to_vec());
            for value in [0x00, 0xFF, jpeg[at] ^ 0x10] {
                let mut bad = jpeg.to_vec();
                bad[at] = value;
                let _ = seal_photo(bad);
            }
        }
    }
}

#[test]
fn the_message_body_carries_the_note() {
    let note = note();
    let body = photo_body(note.clone()).unwrap();
    assert!(body.starts_with("Fotoğraf"));
    assert!(body.len() < 250);
    assert_eq!(body_preview(body.clone()), "Fotoğraf");
    assert_eq!(body_kind(body), BodyKind::Photo { note });
}

#[test]
fn a_damaged_note_is_never_a_photo() {
    let body = photo_body(note()).unwrap();
    for bad in [format!("{body}A"), format!("{body}="), format!("{body}\n"), body[..body.len() - 1].to_owned()] {
        assert_eq!(body_kind(bad), BodyKind::Unknown);
    }
    let newer = body.replace("mimir-foto:1:", "mimir-foto:2:");
    assert_eq!(body_kind(newer.clone()), BodyKind::Unknown);
    assert!(!body_preview(newer).contains("mimir-foto"));

    invalid(photo_body(PhotoNote { width: 0, ..note() }));
    invalid(photo_body(PhotoNote { height: 2049, ..note() }));
    invalid(photo_body(PhotoNote { size: MAX_PHOTO_BYTES as u32 + 1, ..note() }));
    invalid(photo_body(PhotoNote { key: vec![1; 31], ..note() }));
    for id in ["", "../../etc/passwd", "0b6c2a526a0e4a379d6b0c6f0f2f7a11", "0b6c2a52-6a0e-4a37-9d6b-0c6f0f2f7aé"] {
        invalid(photo_body(PhotoNote { id: id.to_owned(), ..note() }));
    }
}

#[test]
fn typed_text_is_never_taken_for_a_photo() {
    let body = photo_body(note()).unwrap();
    assert_eq!(body_kind(text_body(body.clone())), BodyKind::Text);
    assert_eq!(body_kind(text_body(body.replace(":1:", ":9:"))), BodyKind::Text);
    for text in ["merhaba", "Fotoğraf", "mimir-foto:1:abc", ""] {
        assert_eq!(text_body(text.to_owned()), text);
        assert_eq!(body_preview(text.to_owned()), text);
    }
}
