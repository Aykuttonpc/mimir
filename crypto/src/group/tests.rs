//! Kurallara uymayan bir üyenin üretebileceği commit'ler: açık arayüz bunları
//! kuramadığından kitaplık doğrudan kullanılır.

use super::*;
use crate::DirectoryDevice;

const GRUP: &str = "dddddddd-0000-0000-0000-000000000004";

struct Dev(Arc<CryptoMachine>, Arc<GroupMachine>);

impl Dev {
    fn user(&self) -> String {
        self.0.lock().user_id.clone()
    }

    fn package(&self) -> ClaimedPackage {
        self.1.generate_key_packages(1).unwrap();
        let GroupDevice { user_id, curve25519 } = own_device(&self.0.lock());
        let content = self.1.unpublished_key_packages().pop().unwrap().content;
        ClaimedPackage { user_id, curve25519, content }
    }

    fn item(&self, body: &str) -> Item {
        Item {
            kind: ItemKind::Message,
            conversation_id: GRUP.into(),
            id: "m1".into(),
            body: body.into(),
            sent_at_ms: 1,
        }
    }

    fn apply(&self, epoch: u64, commit: String) -> Result<Option<GroupChange>> {
        self.1.apply_commit(GRUP.into(), 1, epoch, commit)
    }

    fn group(&self) -> Group {
        self.1.lock().groups[GRUP].clone()
    }
}

/// `inside` kadarı gruptadır, hepsi birbirini tanır.
fn setup(count: usize, inside: usize) -> Vec<Dev> {
    let devs: Vec<_> = (0..count)
        .map(|n| {
            let m = CryptoMachine::create(format!("aaaaaaaa-0000-0000-0000-{n:012}"));
            Dev(m.clone(), GroupMachine::create(m))
        })
        .collect();
    for d in &devs {
        for other in &devs {
            let keys = other.0.identity_keys();
            let entry = DirectoryDevice {
                curve25519: keys.curve25519.clone(),
                ed25519: keys.ed25519,
                signature: other.0.registration_signature(),
                approved_by: None,
            };
            d.0.update_directory(other.user(), vec![entry]);
            let _ = d.0.trust_device(other.user(), keys.curve25519);
        }
    }
    let packages = devs[1..inside].iter().map(Dev::package).collect();
    let out = devs[0].1.prepare_create("k".into(), GRUP.into(), 1, packages).unwrap();
    devs[0].1.commit_accepted(GRUP.into(), "k".into()).unwrap();
    for d in &devs[1..inside] {
        d.1.join(GRUP.into(), 1, out.welcome.clone().unwrap()).unwrap();
    }
    devs
}

fn wire(m: MlsMessageOut) -> String {
    base64_encode(m.to_bytes().unwrap())
}

#[test]
fn baskasinin_adini_tasiyan_yaprak_onun_yerine_yazamaz() {
    let d = setup(3, 2);
    // İkinci cihaz, üçüncünün adıyla ama kendi imza anahtarıyla bir yaprak ekler.
    let attacker = d[1].0.lock();
    let forged = CredentialWithKey {
        credential: credential(&d[2].0.lock()).credential,
        signature_key: credential(&attacker).signature_key,
    };
    let own = Provider::new(Entries::new());
    let bundle = KeyPackage::builder()
        .leaf_node_capabilities(capabilities())
        .build(SUITE, &own, &DeviceSigner(&attacker), forged.clone())
        .unwrap();
    let (provider, mut mls) = d[1].group().load().unwrap();
    let build = mls
        .commit_builder()
        .propose_adds([bundle.key_package().clone()])
        .with_aad(serde_json::to_vec(&Note::default()).unwrap())
        .load_psks(provider.storage())
        .unwrap()
        .build(provider.rand(), provider.crypto(), &DeviceSigner(&attacker), |_| true);
    assert!(build.is_err(), "aynı imza anahtarı iki yaprakta olamaz");
    drop(attacker);

    // Bu kez rehberde hiç olmayan yeni bir imza anahtarıyla.
    let stranger = CryptoMachine::create("aaaaaaaa-0000-0000-0000-000000000099".into());
    let stranger = stranger.lock();
    let forged = CredentialWithKey { signature_key: credential(&stranger).signature_key, ..forged };
    let own = Provider::new(Entries::new());
    let bundle = KeyPackage::builder()
        .leaf_node_capabilities(capabilities())
        .build(SUITE, &own, &DeviceSigner(&stranger), forged)
        .unwrap();
    let attacker = d[1].0.lock();
    let (provider, mut mls) = d[1].group().load().unwrap();
    let (commit, welcome, _) = mls
        .commit_builder()
        .propose_adds([bundle.key_package().clone()])
        .with_aad(serde_json::to_vec(&Note::default()).unwrap())
        .load_psks(provider.storage())
        .unwrap()
        .build(provider.rand(), provider.crypto(), &DeviceSigner(&attacker), |_| true)
        .unwrap()
        .stage_commit(&provider)
        .unwrap()
        .into_messages();
    drop(attacker);

    let change = d[0].apply(1, wire(commit)).unwrap().unwrap();
    assert_eq!(change.by.user_id, d[1].user());
    let victim = own_device(&d[2].0.lock());
    let leaf = d[0].1.members(GRUP.into()).unwrap().into_iter().find(|l| l.user_id == victim.user_id);
    assert_eq!(leaf.unwrap().status, LeafStatus::Unknown);
    assert_eq!(d[0].1.seal(d[0].item("x")), Err(GroupError::StaleDevice));
    let plan = d[0].1.plan(GRUP.into(), d.iter().map(Dev::user).collect(), vec![]).unwrap();
    assert_eq!(plan.remove, vec![victim]);

    let MlsMessageBodyIn::Welcome(welcome) = parse(&wire(welcome.unwrap())).unwrap().extract() else {
        panic!()
    };
    let mut fake = StagedWelcome::build_from_welcome(&own, &join_config(), welcome)
        .unwrap()
        .build()
        .unwrap()
        .into_group(&own)
        .unwrap();
    let payload = Payload {
        t: ItemKind::Message,
        f: d[2].user(),
        c: GRUP.into(),
        i: "m1".into(),
        d: "sahte".into(),
        ts: 1,
    };
    let message = fake
        .create_message(&own, &DeviceSigner(&stranger), &serde_json::to_vec(&payload).unwrap())
        .unwrap();
    let text = format!("{WIRE_PREFIX}1:2:{}", wire(message));
    let opened = d[0].1.open(d[2].user(), GRUP.into(), "m1".into(), text);
    assert_eq!(opened.unwrap_err(), GroupError::UnknownDevice);
}

#[test]
fn commit_yapan_baska_kimlige_burunemez() {
    let d = setup(3, 2);
    let stranger = CryptoMachine::create("aaaaaaaa-0000-0000-0000-000000000099".into());
    let stranger = stranger.lock();
    let forged = CredentialWithKey {
        credential: credential(&d[2].0.lock()).credential,
        signature_key: credential(&stranger).signature_key,
    };
    let attacker = d[1].0.lock();
    let (provider, mut mls) = d[1].group().load().unwrap();
    let signer = DeviceSigner(&stranger);
    let (commit, _, _) = mls
        .commit_builder()
        .force_self_update(true)
        .with_aad(serde_json::to_vec(&Note::default()).unwrap())
        .load_psks(provider.storage())
        .unwrap()
        .build_with_new_signer(
            provider.rand(),
            provider.crypto(),
            &DeviceSigner(&attacker),
            NewSignerBundle { signer: &signer, credential_with_key: forged },
            |_| true,
        )
        .unwrap()
        .stage_commit(&provider)
        .unwrap()
        .into_messages();
    drop(attacker);
    let before = d[0].1.epoch(GRUP.into());
    assert_eq!(d[0].apply(1, wire(commit)).unwrap_err(), GroupError::Rejected);
    assert_eq!(d[0].1.epoch(GRUP.into()), before);
    d[0].1.seal(d[0].item("x")).unwrap();
}

#[test]
fn kullanilmayan_oneri_ve_notsuz_commit_reddedilir() {
    for with_note in [true, false] {
        let d = setup(2, 2);
        let attacker = d[1].0.lock();
        let (provider, mut mls) = d[1].group().load().unwrap();
        let aad = if with_note { serde_json::to_vec(&Note::default()).unwrap() } else { vec![] };
        let mut builder = mls.commit_builder().with_aad(aad);
        if with_note {
            builder = builder.propose_group_context_extensions(Extensions::empty()).unwrap();
        }
        let (commit, _, _) = builder
            .load_psks(provider.storage())
            .unwrap()
            .build(provider.rand(), provider.crypto(), &DeviceSigner(&attacker), |_| true)
            .unwrap()
            .stage_commit(&provider)
            .unwrap()
            .into_messages();
        drop(attacker);
        assert_eq!(d[0].apply(1, wire(commit)).unwrap_err(), GroupError::Rejected);
    }
}

#[test]
fn eski_donemin_ozel_anahtari_kalmaz() {
    let d = setup(3, 3);
    let clean = |g: Group| {
        let count = |p: &[u8]| g.entries.keys().filter(|k| k.starts_with(p)).count();
        assert_eq!((count(b"EpochKeyPairs"), count(b"KeyPackage"), count(b"EncryptionKeyPair")), (1, 0, 0));
    };
    for epoch in 1..8 {
        let n = epoch as usize % 3;
        let id = format!("c{epoch}");
        let out = d[n].1.prepare_change(id.clone(), GRUP.into(), vec![], vec![], vec![]).unwrap();
        for (k, other) in d.iter().enumerate() {
            if k == n {
                other.1.commit_accepted(GRUP.into(), id.clone()).unwrap();
            } else {
                other.apply(epoch, out.commit.clone()).unwrap();
            }
            clean(other.group());
        }
    }
    // Tek kullanımlık paketin özel yarısı katılınca gider.
    assert!(d[1].1.lock().keys.packages.is_empty());
}
