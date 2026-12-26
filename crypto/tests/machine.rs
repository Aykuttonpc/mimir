use mimir_crypto::{CryptoError, CryptoMachine, ENVELOPE_NORMAL, ENVELOPE_PREKEY};

const KEY: [u8; 32] = [9; 32];

fn curve(m: &CryptoMachine) -> String {
    m.identity_keys().curve25519
}

/// `from`, `to`'nun rehberdeki tek kullanımlık anahtarıyla giden oturum açar.
fn open(from: &CryptoMachine, to: &CryptoMachine) {
    let otk = to.generate_one_time_keys(1).remove(0);
    to.mark_keys_as_published();
    let keys = to.identity_keys();
    from.start_session(keys.curve25519, keys.ed25519, otk.key, otk.signature).unwrap();
}

#[test]
fn karsilikli_mesajlasma() {
    let ali = CryptoMachine::create("test".into());
    let berk = CryptoMachine::create("test".into());
    assert!(!ali.has_session(curve(&berk)));
    open(&ali, &berk);
    assert!(ali.has_session(curve(&berk)));

    let first = ali.encrypt(curve(&berk), "selam".into()).unwrap();
    assert_eq!(first.kind, ENVELOPE_PREKEY);
    assert_eq!(berk.decrypt(curve(&ali), first).unwrap(), "selam");

    let reply = berk.encrypt(curve(&ali), "selam 👋".into()).unwrap();
    assert_eq!(ali.decrypt(curve(&berk), reply).unwrap(), "selam 👋");

    let next = ali.encrypt(curve(&berk), "nasılsın".into()).unwrap();
    assert_eq!(next.kind, ENVELOPE_NORMAL);
    assert_eq!(berk.decrypt(curve(&ali), next).unwrap(), "nasılsın");
}

#[test]
fn oturum_yokken_sifrelenmez() {
    let ali = CryptoMachine::create("test".into());
    let berk = CryptoMachine::create("test".into());
    assert!(matches!(ali.encrypt(curve(&berk), "x".into()), Err(CryptoError::NoSession)));
}

#[test]
fn iki_taraf_ayni_anda_oturum_acarsa_bulusur() {
    let ali = CryptoMachine::create("test".into());
    let berk = CryptoMachine::create("test".into());
    open(&ali, &berk);
    open(&berk, &ali);

    let from_ali = ali.encrypt(curve(&berk), "ali'den".into()).unwrap();
    let from_berk = berk.encrypt(curve(&ali), "berk'ten".into()).unwrap();
    assert_eq!(berk.decrypt(curve(&ali), from_ali).unwrap(), "ali'den");
    assert_eq!(ali.decrypt(curve(&berk), from_berk).unwrap(), "berk'ten");

    for i in 0..6 {
        let text = format!("tur {i}");
        let a = ali.encrypt(curve(&berk), text.clone()).unwrap();
        assert_eq!(berk.decrypt(curve(&ali), a).unwrap(), text);
        let b = berk.encrypt(curve(&ali), text.clone()).unwrap();
        assert_eq!(ali.decrypt(curve(&berk), b).unwrap(), text);
    }
}

#[test]
fn durum_saklanip_geri_yuklenir() {
    let ali = CryptoMachine::create("test".into());
    let berk = CryptoMachine::create("test".into());
    open(&ali, &berk);
    let first = ali.encrypt(curve(&berk), "ilk".into()).unwrap();
    berk.decrypt(curve(&ali), first).unwrap();

    let stored = berk.export_state(KEY.to_vec()).unwrap();
    let restored = CryptoMachine::restore(stored.clone(), KEY.to_vec()).unwrap();
    assert_eq!(restored.identity_keys(), berk.identity_keys());

    let next = ali.encrypt(curve(&berk), "yeniden açılınca".into()).unwrap();
    assert_eq!(restored.decrypt(curve(&ali), next).unwrap(), "yeniden açılınca");

    assert!(matches!(
        CryptoMachine::restore(stored, vec![1; 32]),
        Err(CryptoError::InvalidPickle)
    ));
    assert!(matches!(
        CryptoMachine::restore("bozuk".into(), KEY.to_vec()),
        Err(CryptoError::InvalidPickle)
    ));
}

#[test]
fn yedek_anahtar_birden_cok_oturum_acar() {
    let ali = CryptoMachine::create("test".into());
    let cem = CryptoMachine::create("test".into());
    let berk = CryptoMachine::create("test".into());

    let fallback = berk.generate_fallback_key().unwrap();
    assert_eq!(berk.unpublished_fallback_key(), Some(fallback.clone()));
    berk.mark_keys_as_published();
    assert_eq!(berk.unpublished_fallback_key(), None);
    let keys = berk.identity_keys();

    for (sender, text) in [(&ali, "ali"), (&cem, "cem")] {
        sender
            .start_session(
                keys.curve25519.clone(),
                keys.ed25519.clone(),
                fallback.key.clone(),
                fallback.signature.clone(),
            )
            .unwrap();
        let envelope = sender.encrypt(keys.curve25519.clone(), text.into()).unwrap();
        assert_eq!(berk.decrypt(curve(sender), envelope).unwrap(), text);
    }
}

#[test]
fn yenilenen_yedek_anahtarin_eskisi_bir_tur_daha_gecerli() {
    let ali = CryptoMachine::create("test".into());
    let berk = CryptoMachine::create("test".into());
    let old = berk.generate_fallback_key().unwrap();
    berk.mark_keys_as_published();
    berk.generate_fallback_key().unwrap();
    berk.mark_keys_as_published();

    let keys = berk.identity_keys();
    ali.start_session(keys.curve25519.clone(), keys.ed25519, old.key, old.signature).unwrap();
    let envelope = ali.encrypt(keys.curve25519, "yolda kalan".into()).unwrap();
    assert_eq!(berk.decrypt(curve(&ali), envelope).unwrap(), "yolda kalan");
}

#[test]
fn baska_cihazin_zarfi_cozulmez() {
    let ali = CryptoMachine::create("test".into());
    let berk = CryptoMachine::create("test".into());
    let cem = CryptoMachine::create("test".into());
    open(&ali, &berk);
    let envelope = ali.encrypt(curve(&berk), "yalnızca berk".into()).unwrap();
    assert!(cem.decrypt(curve(&ali), envelope).is_err());
}

#[test]
fn yedek_anahtarli_ilk_mesaj_ikinci_kez_cozulmez() {
    let ali = CryptoMachine::create("ali".into());
    let berk = CryptoMachine::create("berk".into());
    let fallback = berk.generate_fallback_key().unwrap();
    berk.mark_keys_as_published();
    let keys = berk.identity_keys();
    let mut first = None;
    // Ardışık oturumlar ilkini listeden düşürür; yine de tekrar kabul edilmemeli.
    for i in 0..6 {
        ali.start_session(
            keys.curve25519.clone(),
            keys.ed25519.clone(),
            fallback.key.clone(),
            fallback.signature.clone(),
        )
        .unwrap();
        let envelope = ali.encrypt(keys.curve25519.clone(), format!("mesaj {i}")).unwrap();
        berk.decrypt(curve(&ali), envelope.clone()).unwrap();
        first.get_or_insert(envelope);
    }
    let berk = CryptoMachine::restore(berk.export_state(KEY.to_vec()).unwrap(), KEY.to_vec()).unwrap();
    assert!(berk.decrypt(curve(&ali), first.unwrap()).is_err());
}
