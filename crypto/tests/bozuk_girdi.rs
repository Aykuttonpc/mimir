//! Dışarıdan gelen her metin için: çökme yok, durum bozulmaz.
//! Uzun koşu: `PROPTEST_CASES=100000 cargo test --release --test bozuk_girdi`.

use std::sync::Arc;

use mimir_crypto::{
    verify_signature, ApprovedBy, ClaimedKey, CryptoMachine, DirectoryDevice, Envelope, Item, ItemKind,
};
use proptest::prelude::*;

const ALI: &str = "aaaaaaaa-0000-0000-0000-000000000001";
const BERK: &str = "bbbbbbbb-0000-0000-0000-000000000002";
const SOHBET: &str = "dddddddd-0000-0000-0000-000000000004";
const ONEK: &str = "mimir-e2ee:2:";

type Machine = Arc<CryptoMachine>;

fn curve(m: &Machine) -> String {
    m.identity_keys().curve25519
}

fn entry(m: &Machine) -> DirectoryDevice {
    let keys = m.identity_keys();
    DirectoryDevice {
        curve25519: keys.curve25519,
        ed25519: keys.ed25519,
        signature: m.registration_signature(),
        approved_by: None,
    }
}

fn pair() -> (Machine, Machine) {
    let (ali, berk) = (CryptoMachine::create(ALI.into()), CryptoMachine::create(BERK.into()));
    ali.update_directory(BERK.into(), vec![entry(&berk)]);
    berk.update_directory(ALI.into(), vec![entry(&ali)]);
    let otk = berk.generate_one_time_keys(1).remove(0);
    berk.mark_keys_as_published();
    let claimed = ClaimedKey { curve25519: curve(&berk), key: otk.key, signature: otk.signature };
    ali.open_session(BERK.into(), claimed).unwrap();
    (ali, berk)
}

fn seal(from: &Machine, id: &str, body: &str) -> String {
    let item = Item {
        kind: ItemKind::Message,
        conversation_id: SOHBET.into(),
        id: id.into(),
        body: body.into(),
        sent_at_ms: 1,
    };
    from.seal(BERK.into(), item, None).unwrap()
}

/// Bozuk girdiden sonra dürüst mesaj hâlâ okunmalı.
fn still_works(ali: &Machine, berk: &Machine) {
    let opened = berk.open(ALI.into(), Some(SOHBET.into()), Some("son".into()), seal(ali, "son", "hâlâ buradayım"));
    assert_eq!(opened.unwrap().body, "hâlâ buradayım");
}

fn wire(sender: &str, to: &str, kind: u8, body: &str) -> String {
    format!("{ONEK}{}", serde_json::json!({ "s": sender, "r": { to: (kind, body) } }))
}

/// Anahtar ve imza alanlarına benzeyen metinler: base64, boş, uzun ve rastgele.
fn field() -> impl Strategy<Value = String> {
    prop_oneof![
        "[A-Za-z0-9+/]{43}",
        "[A-Za-z0-9+/]{86}",
        "[A-Za-z0-9+/=_-]{0,300}",
        any::<String>(),
        Just(String::new()),
    ]
}

/// `tests/girdiler` altındaki her dosya; bulunan her hata girdisi buraya eklenir.
#[test]
fn kayitli_girdiler_cokertmez() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/girdiler");
    let mut count = 0;
    for file in std::fs::read_dir(folder).unwrap() {
        let input = std::fs::read_to_string(file.unwrap().path()).unwrap();
        let (ali, berk) = pair();
        let input = input.trim_end().replace("{GONDEREN}", &curve(&ali)).replace("{ALICI}", &curve(&berk));
        assert!(berk.open(ALI.into(), None, None, input.clone()).is_err());
        assert!(CryptoMachine::restore(input, vec![3; 32]).is_err());
        still_works(&ali, &berk);
        count += 1;
    }
    assert!(count > 0);
}

#[test]
fn cok_buyuk_ve_cok_derin_girdi_cokertmez() {
    let (ali, berk) = pair();
    for input in [
        format!("{ONEK}{}", "[".repeat(1_000_000)),
        format!("{ONEK}{}", "{\"r\":".repeat(200_000)),
        wire(&curve(&ali), &curve(&berk), 0, &"A".repeat(5_000_000)),
        wire(&curve(&ali), &curve(&berk), 1, &"A".repeat(5_000_000)),
    ] {
        assert!(berk.open(ALI.into(), None, None, input).is_err());
    }
    still_works(&ali, &berk);
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn rastgele_zarf(text in any::<String>(), kind in any::<u8>(), body in field(), mine in any::<bool>()) {
        let (ali, berk) = pair();
        let sender = if mine { curve(&ali) } else { text.clone() };
        for input in [text.clone(), format!("{ONEK}{text}"), wire(&sender, &curve(&berk), kind, &body)] {
            prop_assert!(berk.open(ALI.into(), None, None, input).is_err());
        }
        let _ = berk.decrypt(curve(&ali), Envelope { kind, body });
        still_works(&ali, &berk);
    }

    #[test]
    fn degistirilmis_zarf_baska_metin_gostermez(at in any::<prop::sample::Index>(), byte in 32u8..127, cut in any::<bool>()) {
        let (ali, berk) = pair();
        let good = seal(&ali, "m1", "özgün");
        let mut bytes = good.clone().into_bytes();
        let i = at.index(bytes.len());
        if cut { bytes.truncate(i) } else { bytes[i] = byte }
        // Zarfın dış JSON'undaki zararsız değişiklik metni etkilemez; etkileyen her şey reddedilir.
        if let Ok(opened) = berk.open(ALI.into(), None, None, String::from_utf8(bytes).unwrap()) {
            prop_assert_eq!((opened.body.as_str(), opened.id.as_str()), ("özgün", "m1"));
        }
        still_works(&ali, &berk);
    }

    /// Karşı tarafın kendisi kötüyse: oturum geçerli, içindeki metin rastgele.
    #[test]
    fn gecerli_oturumdan_rastgele_icerik(text in any::<String>(), f in field(), o in field(), ts in any::<i64>()) {
        let (ali, berk) = pair();
        let nested = serde_json::json!({ "t": "message", "f": f, "o": o, "c": text, "i": text, "d": text, "ts": ts });
        for plain in [text.clone(), nested.to_string()] {
            let e = ali.encrypt(curve(&berk), plain).unwrap();
            let input = wire(&curve(&ali), &curve(&berk), e.kind, &e.body);
            prop_assert!(berk.open(ALI.into(), Some(SOHBET.into()), None, input).is_err());
        }
        prop_assert!(!berk.is_direct(text));
        still_works(&ali, &berk);
    }

    #[test]
    fn rastgele_rehber_ve_anahtar(c in field(), e in field(), s in field(), a in field(), swap in 0u8..4) {
        let (ali, berk) = pair();
        let mut fake = entry(&berk);
        match swap {
            0 => fake.curve25519 = c.clone(),
            1 => fake.ed25519 = e.clone(),
            2 => fake.signature = s.clone(),
            _ => fake = DirectoryDevice { curve25519: c.clone(), ed25519: e.clone(), signature: s.clone(), approved_by: None },
        }
        fake.approved_by = Some(ApprovedBy { ed25519: a.clone(), signature: s.clone() });
        let before = ali.devices_of(BERK.into()).len();
        ali.update_directory(BERK.into(), vec![fake, entry(&berk)]);
        prop_assert_eq!(ali.devices_of(BERK.into()).len(), before);

        let claimed = ClaimedKey { curve25519: curve(&berk), key: c.clone(), signature: s.clone() };
        prop_assert!(ali.open_session(BERK.into(), claimed).is_err());
        prop_assert!(verify_signature(&e, &a, &s).is_err());
        still_works(&ali, &berk);
    }

    #[test]
    fn rastgele_sakli_durum(text in field(), key in prop::collection::vec(any::<u8>(), 0..64), at in any::<prop::sample::Index>(), byte in 32u8..127) {
        prop_assert!(CryptoMachine::restore(text, key.clone()).is_err());
        let (ali, _) = pair();
        prop_assert_eq!(ali.export_state(key.clone()).is_ok(), key.len() == 32);
        let mut stored = ali.export_state(vec![3; 32]).unwrap().into_bytes();
        let i = at.index(stored.len());
        stored[i] = byte;
        if let Ok(restored) = CryptoMachine::restore(String::from_utf8(stored).unwrap(), vec![3; 32]) {
            prop_assert_eq!(curve(&restored), curve(&ali));
        }
    }
}
