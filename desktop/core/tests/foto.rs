//! Fotoğrafın gerçek sunucudan geçişi. `desktop/e2e.sh` çalıştırır; sunucunun klasörüne de bakar.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mimir_client::{Client, Error, Store};

const PHOTO: &[u8] = include_bytes!("../../../crypto/tests/veri/konumlu.jpg");

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} yok; desktop/e2e.sh ile çalıştır"))
}

fn person(name: &str) -> Client {
    let client = Client::new(&env("MIMIR_TEST_URL"), Arc::new(Store::in_memory([7; 32]).unwrap())).unwrap();
    // Giriş uçları dakikada on denemeyle sınırlı.
    let begun = Instant::now();
    while let Err(e) = client.login(name, &env("MIMIR_TEST_PASSWORD")) {
        assert!(begun.elapsed() < Duration::from_secs(90), "giriş: {e:?}");
        std::thread::sleep(Duration::from_secs(5));
    }
    client
}

fn id(client: &Client) -> String {
    client.me().unwrap().id
}

fn files() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![PathBuf::from(env("Photos__Directory"))];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.path().is_dir() { folders.push(entry.path()) } else { found.push(entry.path()) }
        }
    }
    found
}

/// Sınıra yakın boyda, yapısı geçerli bir JPEG.
fn large() -> Vec<u8> {
    let mut jpeg = PHOTO[..PHOTO.len() - 2].to_vec();
    jpeg.extend((0..1_900_000u32).map(|i| (i % 251) as u8));
    jpeg.extend([0xFF, 0xD9]);
    jpeg
}

fn send(from: &Client, chat: &str, jpeg: &[u8]) -> (String, Vec<u8>) {
    let photo = from.add_photo(chat, jpeg.to_vec()).unwrap();
    assert_eq!(from.messages(chat, None).unwrap().last().unwrap().status, "sending");
    from.retry(&photo).unwrap();
    let shown = from.messages(chat, None).unwrap().pop().unwrap();
    assert_eq!((shown.status.as_str(), shown.body.as_str()), ("sent", "Fotoğraf"));
    let bytes = from.photo(&photo).unwrap();
    (photo, bytes)
}

fn receive(client: &Client, photo: &str) -> mimir_client::Result<Vec<u8>> {
    client.sync().unwrap();
    client.fetch_photos().unwrap();
    client.photo(photo)
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn fotograf_birebir_ve_grupta_bayt_bayt_ulasir() {
    let (gizem, hale, irem) = (person("gizem"), person("hale"), person("irem"));
    let chat = gizem.open_direct(&id(&hale)).unwrap();
    hale.refresh_conversations().unwrap();
    assert!(files().is_empty());

    // Birebir: sunucudaki dosya şifreli, konum bilgisi hiç yüklenmemiş
    let (photo, sent) = send(&gizem, &chat, &large());
    assert!(sent.len() > 1_900_000);
    assert!(!sent.windows(4).any(|w| w == b"Exif"));
    let stored = files();
    assert_eq!(stored.len(), 1);
    let sealed = std::fs::read(&stored[0]).unwrap();
    assert!(!sealed.windows(64).any(|w| w == &sent[sent.len() / 2..sent.len() / 2 + 64]));

    assert_eq!(hale.sync().unwrap().received, 1);
    assert_eq!(hale.sync().unwrap().received, 0, "fotoğrafı bekleyen mesaj yeniden sayılmaz");
    let conversation = hale.conversations().unwrap().remove(0);
    assert_eq!((conversation.last_text.as_deref(), conversation.unread), (Some("Fotoğraf"), 1));
    let view = hale.messages(&chat, None).unwrap().pop().unwrap().photo.unwrap();
    assert!(view.width > 0 && view.height > 0);
    gizem.sync().unwrap();
    assert_eq!(files().len(), 1, "alıcı indirmeden dosya silinmez");
    hale.fetch_photos().unwrap();
    assert!(files().is_empty(), "herkes alınca dosya silinir");
    assert_eq!(hale.photo(&photo).unwrap(), sent);

    // Gönderilmiş fotoğraf yeniden denenirse ikinci kez gitmez; metne çevrilemez
    gizem.retry(&photo).unwrap();
    assert!(gizem.edit(&photo, "metin").is_err());
    assert_eq!(hale.sync().unwrap().received, 0);

    // Elle yazılan ek tanımı metin kalır
    gizem.send(&chat, "mimir-foto:1:deneme").unwrap();
    hale.sync().unwrap();
    let typed = hale.messages(&chat, None).unwrap().pop().unwrap();
    assert!(typed.photo.is_none() && typed.body.contains("mimir-foto:1:deneme"));

    // Grup: dosya son üye alana kadar durur
    let group = gizem.create_group("Foto", &[id(&hale), id(&irem)], false).unwrap();
    hale.refresh_conversations().unwrap();
    irem.refresh_conversations().unwrap();
    let (photo, sent) = send(&gizem, &group, PHOTO);
    assert_eq!(receive(&hale, &photo).unwrap(), sent);
    gizem.sync().unwrap();
    assert_eq!(files().len(), 1);
    assert_eq!(receive(&irem, &photo).unwrap(), sent);
    assert!(files().is_empty());

    // Sunucuda bozulan fotoğraf gösterilmez, kuyruğu da tutmaz
    let (photo, _) = send(&gizem, &chat, PHOTO);
    let file = files().remove(0);
    let mut bytes = std::fs::read(&file).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    std::fs::write(&file, bytes).unwrap();
    assert!(matches!(receive(&hale, &photo), Err(Error::PhotoGone)));
    gizem.sync().unwrap();
    assert!(files().is_empty());

    // Silinen mesajın dosyası da gider
    let (photo, _) = send(&gizem, &chat, PHOTO);
    gizem.delete(&photo).unwrap();
    assert!(files().is_empty());
    assert!(matches!(gizem.photo(&photo), Err(Error::NotFound)));
    hale.sync().unwrap();
    assert!(hale.fetch_photos().is_ok());
    assert!(!hale.messages(&chat, None).unwrap().iter().any(|m| m.id == photo));

    // Fotoğraf olmayan dosya kaydedilmez
    let before = gizem.messages(&chat, None).unwrap().len();
    assert!(matches!(gizem.add_photo(&chat, b"GIF89a".to_vec()), Err(Error::BadPhoto)));
    assert_eq!(gizem.messages(&chat, None).unwrap().len(), before);
}
