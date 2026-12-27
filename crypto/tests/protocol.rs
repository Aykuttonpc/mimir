use std::sync::Arc;

use mimir_crypto::{
    is_sealed, ApprovedBy, ClaimedKey, CryptoError, CryptoMachine, DirectoryDevice, Item, ItemKind,
    PeerTrust,
};

const ALI: &str = "aaaaaaaa-0000-0000-0000-000000000001";
const BERK: &str = "BBBBBBBB-0000-0000-0000-000000000002";
const CEM: &str = "cccccccc-0000-0000-0000-000000000003";
const SOHBET: &str = "dddddddd-0000-0000-0000-000000000004";
const KEY: [u8; 32] = [3; 32];

type Machine = Arc<CryptoMachine>;

fn machine(user: &str) -> Machine {
    CryptoMachine::create(user.into())
}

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

fn sessions(from: &Machine, user: &str, devices: &[&Machine]) {
    for missing in from.missing_sessions(user.into()) {
        let target = devices.iter().find(|d| curve(d) == missing).unwrap();
        let otk = target.generate_one_time_keys(1).remove(0);
        target.mark_keys_as_published();
        from.open_session(
            user.into(),
            ClaimedKey { curve25519: missing, key: otk.key, signature: otk.signature },
        )
        .unwrap();
    }
}

fn message(id: &str, body: &str) -> Item {
    Item {
        kind: ItemKind::Message,
        conversation_id: SOHBET.into(),
        id: id.into(),
        body: body.into(),
        sent_at_ms: 1_000,
    }
}

fn pair() -> (Machine, Machine) {
    let (ali, berk) = (machine(ALI), machine(BERK));
    assert_eq!(ali.update_directory(ALI.into(), vec![entry(&ali)]), PeerTrust::NoDevices);
    assert_eq!(berk.update_directory(BERK.into(), vec![entry(&berk)]), PeerTrust::NoDevices);
    assert_eq!(ali.update_directory(BERK.into(), vec![entry(&berk)]), PeerTrust::Trusted);
    assert_eq!(berk.update_directory(ALI.into(), vec![entry(&ali)]), PeerTrust::Trusted);
    sessions(&ali, BERK, &[&berk]);
    (ali, berk)
}

fn receive(to: &Machine, from: &str, id: &str, wire: &str) -> Result<String, CryptoError> {
    to.open(from.into(), Some(SOHBET.into()), Some(id.into()), wire.into()).map(|o| o.body)
}

#[test]
fn mesaj_gider_ve_baglamiyla_dogrulanir() {
    let (ali, berk) = pair();
    let wire = ali.seal(BERK.into(), message("m1", "selam"), None).unwrap();
    assert!(is_sealed(&wire));
    assert!(!wire.contains("selam"));
    assert_eq!(receive(&berk, ALI, "M1", &wire).unwrap(), "selam");
    assert!(receive(&berk, ALI, "m1", &wire).is_err());
}

#[test]
fn sunucu_mesaji_baska_yere_ilistiremez() {
    let (ali, berk) = pair();
    let wire = ali.seal(BERK.into(), message("m1", "bir"), None).unwrap();
    assert!(matches!(receive(&berk, ALI, "m2", &wire), Err(CryptoError::ContextMismatch)));

    let wire = ali.seal(BERK.into(), message("m3", "iki"), None).unwrap();
    let elsewhere = berk.open(ALI.into(), Some(CEM.into()), Some("m3".into()), wire);
    assert!(matches!(elsewhere, Err(CryptoError::ContextMismatch)));

    let wire = ali.seal(BERK.into(), message("m4", "üç"), None).unwrap();
    assert!(matches!(receive(&berk, CEM, "m4", &wire), Err(CryptoError::UnknownDevice)));
}

#[test]
fn kimligi_imzalanmamis_cihaz_kabul_edilmez() {
    let (ali, berk, araci) = (machine(ALI), machine(BERK), machine(BERK));
    // Sunucu, Berk'in imza anahtarını gösterip kendi şifreleme anahtarını veriyor.
    let mut sahte = entry(&berk);
    sahte.curve25519 = curve(&araci);
    assert_eq!(ali.update_directory(BERK.into(), vec![sahte]), PeerTrust::NoDevices);

    // Başka bir hesabın geçerli kaydı da Berk'inmiş gibi sunulamaz.
    assert_eq!(ali.update_directory(BERK.into(), vec![entry(&machine(CEM))]), PeerTrust::NoDevices);
    let sent = ali.seal(BERK.into(), message("m1", "x"), None);
    assert!(matches!(sent, Err(CryptoError::UnknownDevice)));
}

#[test]
fn sonradan_eklenen_cihaza_onaysiz_gonderilmez() {
    let (ali, berk) = pair();
    let araci = machine(BERK);
    let trust = ali.update_directory(BERK.into(), vec![entry(&berk), entry(&araci)]);
    assert_eq!(trust, PeerTrust::NewDevice);
    let wire = ali.seal(BERK.into(), message("m1", "gizli"), None).unwrap();
    assert!(matches!(receive(&araci, ALI, "m1", &wire), Err(CryptoError::NotForThisDevice)));

    let only_new = ali.update_directory(BERK.into(), vec![entry(&araci)]);
    assert_eq!(only_new, PeerTrust::IdentityChanged);
    let blocked = ali.seal(BERK.into(), message("m2", "gizli"), None);
    assert!(matches!(blocked, Err(CryptoError::UntrustedDevice)));

    ali.trust_device(BERK.into(), curve(&araci)).unwrap();
    assert_eq!(ali.trust(BERK.into()), PeerTrust::Trusted);
}

#[test]
fn onaysiz_cihazdan_gelen_zarf_tuketilmez() {
    let (ali, berk) = pair();
    let yeni = machine(ALI);
    yeni.update_directory(ALI.into(), vec![entry(&yeni)]);
    yeni.update_directory(BERK.into(), vec![entry(&berk)]);
    sessions(&yeni, BERK, &[&berk]);
    let wire = yeni.seal(BERK.into(), message("m1", "ben yeni telefon"), None).unwrap();

    assert!(matches!(receive(&berk, ALI, "m1", &wire), Err(CryptoError::UnknownDevice)));
    berk.update_directory(ALI.into(), vec![entry(&ali), entry(&yeni)]);
    assert!(matches!(receive(&berk, ALI, "m1", &wire), Err(CryptoError::UntrustedDevice)));
    berk.trust_device(ALI.into(), curve(&yeni)).unwrap();
    assert_eq!(receive(&berk, ALI, "m1", &wire).unwrap(), "ben yeni telefon");
}

#[test]
fn onaylanan_bilgisayar_her_yerde_calisir() {
    let (telefon, berk) = pair();
    let pc = machine(ALI);
    pc.update_directory(ALI.into(), vec![entry(&telefon), entry(&pc)]);
    pc.update_directory(BERK.into(), vec![entry(&berk)]);

    let trust = telefon.update_directory(ALI.into(), vec![entry(&telefon), entry(&pc)]);
    assert_eq!(trust, PeerTrust::IdentityChanged);
    let signature = telefon.approve_own_device(curve(&pc)).unwrap();

    let mut approved = entry(&pc);
    let ed25519 = telefon.identity_keys().ed25519;
    approved.approved_by = Some(ApprovedBy { ed25519, signature });
    let trust = berk.update_directory(ALI.into(), vec![entry(&telefon), approved]);
    assert_eq!(trust, PeerTrust::Trusted);

    sessions(&berk, ALI, &[&telefon, &pc]);
    let wire = berk.seal(ALI.into(), message("m1", "ikinize de"), None).unwrap();
    assert_eq!(receive(&telefon, BERK, "m1", &wire).unwrap(), "ikinize de");
    assert_eq!(receive(&pc, BERK, "m1", &wire).unwrap(), "ikinize de");

    // Bilgisayardan yazılan, bilgisayar telefonu onaylayınca telefonda da görünür.
    pc.approve_own_device(curve(&telefon)).unwrap();
    sessions(&pc, BERK, &[&berk]);
    sessions(&pc, ALI, &[&telefon]);
    let wire = pc.seal(BERK.into(), message("m2", "pc'den"), None).unwrap();
    assert_eq!(receive(&berk, ALI, "m2", &wire).unwrap(), "pc'den");
    assert_eq!(receive(&telefon, ALI, "m2", &wire).unwrap(), "pc'den");
}

#[test]
fn sahte_onay_ise_yaramaz() {
    let (ali, berk) = pair();
    let araci = machine(BERK);
    let mut sahte = entry(&araci);
    araci.update_directory(BERK.into(), vec![entry(&berk)]);
    let kendi = araci.approve_own_device(curve(&berk)).unwrap();
    for ed25519 in [araci.identity_keys().ed25519, berk.identity_keys().ed25519] {
        sahte.approved_by = Some(ApprovedBy { ed25519, signature: kendi.clone() });
        let trust = ali.update_directory(BERK.into(), vec![entry(&berk), sahte.clone()]);
        assert_eq!(trust, PeerTrust::NewDevice);
    }
}

#[test]
fn guvenlik_kodu_iki_tarafta_ayni() {
    let (ali, berk) = pair();
    let code = ali.safety_number(BERK.into()).unwrap();
    assert_eq!(code.len(), 71);
    assert_eq!(berk.safety_number(ALI.into()).unwrap(), code);

    // Araya giren cihaz bir tarafa gösterilirse kodlar tutmaz.
    ali.update_directory(BERK.into(), vec![entry(&berk), entry(&machine(BERK))]);
    assert_ne!(ali.safety_number(BERK.into()).unwrap(), code);
    assert_eq!(ali.safety_number(CEM.into()), None);
}

#[test]
fn arama_yaniti_yalnizca_arayan_cihaza_gider() {
    let (telefon, berk) = pair();
    let mut offer = message("arama-1", "sdp");
    offer.kind = ItemKind::CallOffer;
    let wire = telefon.seal(BERK.into(), offer, None).unwrap();
    let opened = berk.open(ALI.into(), None, None, wire).unwrap();
    assert_eq!((opened.kind, opened.id.as_str()), (ItemKind::CallOffer, "arama-1"));
    assert_eq!(opened.sender_device, curve(&telefon));

    let mut answer = message("arama-1", "yanıt");
    answer.kind = ItemKind::CallAnswer;
    let wire = berk.seal(ALI.into(), answer.clone(), Some(opened.sender_device)).unwrap();
    assert_eq!(telefon.open(BERK.into(), None, None, wire).unwrap().body, "yanıt");
    let nobody = berk.seal(ALI.into(), answer, Some("yok".into()));
    assert!(matches!(nobody, Err(CryptoError::NoSession)));
}

#[test]
fn sohbetin_karsi_tarafi_degistirilemez() {
    let (ali, berk) = pair();
    let cem = machine(CEM);
    ali.remember_direct(SOHBET.into(), BERK.into()).unwrap();
    ali.update_directory(CEM.into(), vec![entry(&cem)]);
    let wrong = ali.seal(CEM.into(), message("m1", "x"), None);
    assert!(matches!(wrong, Err(CryptoError::ContextMismatch)));
    assert!(ali.is_direct(SOHBET.to_uppercase()));
    assert!(!berk.is_direct(SOHBET.into()));
}

#[test]
fn birebir_aramaya_baskasi_sokulamaz() {
    let (ali, berk) = pair();
    let cem = machine(CEM);
    ali.update_directory(CEM.into(), vec![entry(&cem)]);
    cem.update_directory(CEM.into(), vec![entry(&cem)]);
    cem.update_directory(ALI.into(), vec![entry(&ali)]);
    sessions(&cem, ALI, &[&ali]);
    let mut offer = message("arama-1", "sdp");
    offer.kind = ItemKind::CallOffer;
    let early = cem.seal(ALI.into(), offer.clone(), None).unwrap();
    // Arama tek başına sohbeti kimseye bağlamaz.
    ali.open(CEM.into(), None, None, early).unwrap();
    assert!(!ali.is_direct(SOHBET.into()));

    ali.remember_direct(SOHBET.into(), BERK.into()).unwrap();
    for kind in [ItemKind::CallOffer, ItemKind::CallAnswer, ItemKind::CallIce] {
        offer.kind = kind;
        let wire = cem.seal(ALI.into(), offer.clone(), None).unwrap();
        assert!(matches!(ali.open(CEM.into(), None, None, wire), Err(CryptoError::ContextMismatch)));
        assert!(matches!(ali.seal(CEM.into(), offer.clone(), None), Err(CryptoError::ContextMismatch)));
        let wire = ali.seal(BERK.into(), offer.clone(), None).unwrap();
        berk.open(ALI.into(), None, None, wire).unwrap();
    }
}

#[test]
fn guven_kararlari_saklanir() {
    let (ali, berk) = pair();
    ali.remember_direct(SOHBET.into(), BERK.into()).unwrap();
    let state = ali.export_state(KEY.to_vec()).unwrap();
    let ali = CryptoMachine::restore(state, KEY.to_vec()).unwrap();
    assert!(ali.is_direct(SOHBET.into()));
    let trust = ali.update_directory(BERK.into(), vec![entry(&machine(BERK))]);
    assert_eq!(trust, PeerTrust::IdentityChanged);
    assert_eq!(ali.update_directory(BERK.into(), vec![entry(&berk)]), PeerTrust::Trusted);
    let wire = ali.seal(BERK.into(), message("m1", "hâlâ buradayız"), None).unwrap();
    assert_eq!(receive(&berk, ALI, "m1", &wire).unwrap(), "hâlâ buradayız");
}

#[test]
fn ilk_gorulen_kendi_cihazina_kendiliginden_guvenilmez() {
    let (ali, berk, hayalet) = (machine(ALI), machine(BERK), machine(ALI));
    let trust = ali.update_directory(ALI.into(), vec![entry(&ali), entry(&hayalet)]);
    assert_eq!(trust, PeerTrust::IdentityChanged);
    ali.update_directory(BERK.into(), vec![entry(&berk)]);
    assert!(ali.missing_sessions(ALI.into()).is_empty());

    // Sunucu hayaleti iki tarafa da gösterse bile kodlar tutmaz.
    berk.update_directory(BERK.into(), vec![entry(&berk)]);
    berk.update_directory(ALI.into(), vec![entry(&ali), entry(&hayalet)]);
    assert_ne!(ali.safety_number(BERK.into()), berk.safety_number(ALI.into()));

    // Cihaz gerçekten Ali'ninse onayladığında kodlar yeniden aynı olur.
    ali.approve_own_device(curve(&hayalet)).unwrap();
    assert_eq!(ali.safety_number(BERK.into()), berk.safety_number(ALI.into()));
}

#[test]
fn kendi_cihaz_kodu_iki_cihazda_ayni_araya_girende_farkli() {
    let (telefon, pc, hayalet) = (machine(ALI), machine(ALI), machine(ALI));
    let all = || vec![entry(&telefon), entry(&pc), entry(&hayalet)];
    telefon.update_directory(ALI.into(), all());
    pc.update_directory(ALI.into(), all());

    let code = telefon.own_device_code(curve(&pc)).unwrap();
    assert_eq!(pc.own_device_code(curve(&telefon)).unwrap(), code);
    assert_eq!(code.chars().filter(char::is_ascii_digit).count(), 60);
    assert_ne!(telefon.own_device_code(curve(&hayalet)).unwrap(), code);

    // Bir cihazın onaylanması ötekilerin kodunu değiştirmez.
    telefon.approve_own_device(curve(&hayalet)).unwrap();
    assert_eq!(telefon.own_device_code(curve(&pc)).unwrap(), code);

    // Rehberden kalkan cihaz karşılaştırılmaz.
    telefon.update_directory(ALI.into(), vec![entry(&telefon)]);
    assert_eq!(telefon.own_device_code(curve(&pc)), None);
}

#[test]
fn onayli_eski_cihaz_yeni_cihaza_otekileri_de_tanitir() {
    let (telefon, tablet, pc) = (machine(ALI), machine(ALI), machine(ALI));
    telefon.update_directory(ALI.into(), vec![entry(&telefon), entry(&tablet)]);
    let signature = telefon.approve_own_device(curve(&tablet)).unwrap();
    let mut approved = entry(&tablet);
    approved.approved_by = Some(ApprovedBy { ed25519: telefon.identity_keys().ed25519, signature });
    let list = || vec![entry(&telefon), approved.clone(), entry(&pc)];

    pc.update_directory(ALI.into(), list());
    assert!(pc.devices_of(ALI.into()).iter().all(|d| !d.trusted));
    pc.approve_own_device(curve(&telefon)).unwrap();
    assert_eq!(pc.update_directory(ALI.into(), list()), PeerTrust::Trusted);
}

#[test]
fn eski_surumde_guvenilen_kendi_cihazi_guvenilir_kalir() {
    let (telefon, pc) = (machine(ALI), machine(ALI));
    telefon.update_directory(ALI.into(), vec![entry(&telefon), entry(&pc)]);
    // Eski sürüm ilk görülen cihazı kendiliğinden güvenilir yazıyordu; kayıt aynı biçimde.
    telefon.trust_device(ALI.into(), curve(&pc)).unwrap();
    let state = telefon.export_state(KEY.to_vec()).unwrap();
    let telefon = CryptoMachine::restore(state, KEY.to_vec()).unwrap();
    let trust = telefon.update_directory(ALI.into(), vec![entry(&telefon), entry(&pc)]);
    assert_eq!(trust, PeerTrust::Trusted);
}
