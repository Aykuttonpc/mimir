use mimir_crypto::{CryptoError, Device, Envelope, Session, ENVELOPE_NORMAL, ENVELOPE_PREKEY};

const KEY: [u8; 32] = [7; 32];

/// Ali, Berk'in rehberdeki anahtarlarıyla oturum açar; Berk ilk mesajla oturumu kurar.
fn handshake(first: &str) -> (Device, Device, Session, Session) {
    let ali = Device::new();
    let mut berk = Device::new();

    let otk = berk.generate_one_time_keys(1).remove(0);
    berk.mark_keys_as_published();
    let berk_keys = berk.identity_keys();

    let mut ali_session = ali
        .start_session(&berk_keys.curve25519, &berk_keys.ed25519, &otk.key, &otk.signature)
        .unwrap();
    let envelope = ali_session.encrypt(first).unwrap();
    assert_eq!(envelope.kind, ENVELOPE_PREKEY);

    let (berk_session, plaintext) =
        berk.accept_session(&ali.identity_keys().curve25519, &envelope).unwrap();
    assert_eq!(plaintext, first);
    (ali, berk, ali_session, berk_session)
}

#[test]
fn iki_yonlu_mesajlasma() {
    let (_, _, mut ali, mut berk) = handshake("selam");
    assert_eq!(ali.session_id(), berk.session_id());

    let reply = berk.encrypt("aleyküm selam 👋").unwrap();
    assert_eq!(reply.kind, ENVELOPE_NORMAL);
    assert_eq!(ali.decrypt(&reply).unwrap(), "aleyküm selam 👋");

    for i in 0..20 {
        let text = format!("mesaj {i}");
        let (from, to) = if i % 3 == 0 { (&mut berk, &mut ali) } else { (&mut ali, &mut berk) };
        let envelope = from.encrypt(&text).unwrap();
        assert_eq!(to.decrypt(&envelope).unwrap(), text);
    }
}

#[test]
fn sirasi_bozuk_mesajlar_cozulur() {
    let (_, _, mut ali, mut berk) = handshake("ilk");
    let reply = berk.encrypt("tamam").unwrap();
    ali.decrypt(&reply).unwrap();

    let a = ali.encrypt("bir").unwrap();
    let b = ali.encrypt("iki").unwrap();
    let c = ali.encrypt("üç").unwrap();
    assert_eq!(berk.decrypt(&c).unwrap(), "üç");
    assert_eq!(berk.decrypt(&a).unwrap(), "bir");
    assert_eq!(berk.decrypt(&b).unwrap(), "iki");
}

#[test]
fn ayni_mesaj_ikinci_kez_cozulmez() {
    let (_, _, mut ali, mut berk) = handshake("ilk");
    let reply = berk.encrypt("tamam").unwrap();
    ali.decrypt(&reply).unwrap();
    assert!(matches!(ali.decrypt(&reply), Err(CryptoError::DecryptionFailed)));
}

#[test]
fn bozulmus_zarf_reddedilir() {
    let (_, _, mut ali, mut berk) = handshake("ilk");
    let mut envelope = berk.encrypt("gizli").unwrap();
    let mut body = envelope.body.into_bytes();
    let mid = body.len() / 2;
    body[mid] = if body[mid] == b'A' { b'B' } else { b'A' };
    envelope.body = String::from_utf8(body).unwrap();
    assert!(ali.decrypt(&envelope).is_err());
}

#[test]
fn ucuncu_cihaz_okuyamaz() {
    let (_, _, mut ali, _) = handshake("ilk");
    let (_, _, _, mut baskasi) = handshake("başka sohbet");
    let envelope = ali.encrypt("yalnızca Berk'e").unwrap();
    assert!(baskasi.decrypt(&envelope).is_err());
}

#[test]
fn sahte_imzali_anahtarla_oturum_acilmaz() {
    let ali = Device::new();
    let mut berk = Device::new();
    let mut saldirgan = Device::new();

    let berk_keys = berk.identity_keys();
    berk.generate_one_time_keys(1);
    // Sunucu, Berk'in anahtarı yerine saldırganınkini vermeye çalışıyor.
    let sahte = saldirgan.generate_one_time_keys(1).remove(0);

    let result =
        ali.start_session(&berk_keys.curve25519, &berk_keys.ed25519, &sahte.key, &sahte.signature);
    assert!(matches!(result, Err(CryptoError::InvalidSignature)));
}

#[test]
fn tek_kullanimlik_anahtar_ikinci_kez_kullanilamaz() {
    let ali = Device::new();
    let cem = Device::new();
    let mut berk = Device::new();
    let otk = berk.generate_one_time_keys(1).remove(0);
    berk.mark_keys_as_published();
    let keys = berk.identity_keys();

    let mut s1 = ali.start_session(&keys.curve25519, &keys.ed25519, &otk.key, &otk.signature).unwrap();
    let mut s2 = cem.start_session(&keys.curve25519, &keys.ed25519, &otk.key, &otk.signature).unwrap();

    berk.accept_session(&ali.identity_keys().curve25519, &s1.encrypt("ilk").unwrap()).unwrap();
    let second = berk.accept_session(&cem.identity_keys().curve25519, &s2.encrypt("ikinci").unwrap());
    assert!(matches!(second, Err(CryptoError::SessionCreationFailed)));
}

#[test]
fn durum_saklanip_geri_yuklenir() {
    let (ali_device, _, ali, mut berk) = handshake("ilk");

    let device_pickle = ali_device.pickle(&KEY).unwrap();
    let session_pickle = ali.pickle(&KEY).unwrap();
    drop(ali);

    let restored_device = Device::from_pickle(&device_pickle, &KEY).unwrap();
    assert_eq!(restored_device.identity_keys(), ali_device.identity_keys());

    let mut restored = Session::from_pickle(&session_pickle, &KEY).unwrap();
    let envelope = berk.encrypt("yeniden açıldıktan sonra").unwrap();
    assert_eq!(restored.decrypt(&envelope).unwrap(), "yeniden açıldıktan sonra");

    assert!(matches!(Session::from_pickle(&session_pickle, &[1; 32]), Err(CryptoError::InvalidPickle)));
    assert!(matches!(ali_device.pickle(&[0; 16]), Err(CryptoError::InvalidPickleKey)));
}

#[test]
fn gecersiz_girdi_hata_dondurur() {
    let mut cihaz = Device::new();
    let keys = cihaz.identity_keys();
    assert!(matches!(
        cihaz.start_session("bozuk", &keys.ed25519, "bozuk", "bozuk"),
        Err(CryptoError::InvalidSignature)
    ));
    let cop = Envelope { kind: 9, body: "!!".into() };
    assert!(cihaz.accept_session(&keys.curve25519, &cop).is_err());
}

#[test]
fn yuklenen_anahtarlar_yeniden_listelenmez() {
    let mut cihaz = Device::new();
    let keys = cihaz.generate_one_time_keys(5);
    assert_eq!(keys.len(), 5);
    assert_eq!(cihaz.unpublished_one_time_keys().len(), 5);
    cihaz.mark_keys_as_published();
    assert!(cihaz.unpublished_one_time_keys().is_empty());
}
