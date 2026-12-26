//! İki ve üç cihazın rastgele sırayla yazışması: her mesaj ya doğru okunur ya da
//! hata verir; yanlış metin, yanlış gönderen ya da ikinci kez gösterim olmaz.

use std::collections::BTreeSet;
use std::sync::Arc;

use mimir_crypto::{ApprovedBy, ClaimedKey, CryptoMachine, DirectoryDevice, Item, ItemKind};
use proptest::prelude::*;

const ALI: &str = "aaaaaaaa-0000-0000-0000-000000000001";
const BERK: &str = "bbbbbbbb-0000-0000-0000-000000000002";
const SOHBET: &str = "dddddddd-0000-0000-0000-000000000004";
const KEY: [u8; 32] = [3; 32];

struct Device {
    user: &'static str,
    machine: Arc<CryptoMachine>,
    saved: String,
}

struct Sent {
    from: usize,
    id: String,
    body: String,
    wire: String,
}

#[derive(Debug, Clone)]
enum Step {
    Send(usize),
    Deliver(prop::sample::Index, usize),
    Restart(usize),
    /// Eski yedeğe dönmüş cihaz: oturum bozulabilir ama yanlış metin çıkmamalı.
    Rollback(usize),
    /// Sunucu yeni oturum açtırıyor (anahtar yeniden alınıyor).
    NewSession(usize, usize, bool),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        5 => (0usize..3).prop_map(Step::Send),
        8 => (any::<prop::sample::Index>(), 0usize..3).prop_map(|(m, d)| Step::Deliver(m, d)),
        1 => (0usize..3).prop_map(Step::Restart),
        1 => (0usize..3).prop_map(Step::Rollback),
        1 => (0usize..3, 0usize..3, any::<bool>()).prop_map(|(a, b, f)| Step::NewSession(a, b, f)),
    ]
}

fn curve(d: &Device) -> String {
    d.machine.identity_keys().curve25519
}

fn claim(from: &Device, to: &Device, fallback: bool) {
    let key = if fallback {
        to.machine.generate_fallback_key();
        to.machine.unpublished_fallback_key().unwrap()
    } else {
        to.machine.generate_one_time_keys(1).remove(0)
    };
    to.machine.mark_keys_as_published();
    let claimed = ClaimedKey { curve25519: curve(to), key: key.key, signature: key.signature };
    from.machine.open_session(to.user.into(), claimed).unwrap();
}

/// İlk `count` cihaz: Ali'nin telefonu, Berk'in telefonu, Ali'nin bilgisayarı.
fn devices(count: usize) -> Vec<Device> {
    let devices: Vec<Device> = [ALI, BERK, ALI][..count]
        .iter()
        .map(|user| {
            let machine = CryptoMachine::create((*user).into());
            Device { user, saved: machine.export_state(KEY.to_vec()).unwrap(), machine }
        })
        .collect();
    let mut entries: Vec<DirectoryDevice> = devices
        .iter()
        .map(|d| {
            let keys = d.machine.identity_keys();
            let signature = d.machine.registration_signature();
            DirectoryDevice { curve25519: keys.curve25519, ed25519: keys.ed25519, signature, approved_by: None }
        })
        .collect();
    let of = |user: &str, entries: &[DirectoryDevice]| -> Vec<DirectoryDevice> {
        devices.iter().zip(entries).filter(|(d, _)| d.user == user).map(|(_, e)| e.clone()).collect()
    };
    for d in &devices {
        d.machine.update_directory(ALI.into(), of(ALI, &entries));
        d.machine.update_directory(BERK.into(), of(BERK, &entries));
    }
    if count == 3 {
        let signature = devices[0].machine.approve_own_device(curve(&devices[2])).unwrap();
        devices[2].machine.approve_own_device(curve(&devices[0])).unwrap();
        entries[2].approved_by = Some(ApprovedBy { ed25519: entries[0].ed25519.clone(), signature });
        devices[1].machine.update_directory(ALI.into(), of(ALI, &entries));
    }
    devices
}

fn send(devices: &[Device], from: usize, number: usize) -> Sent {
    let d = &devices[from];
    let peer = if d.user == ALI { BERK } else { ALI };
    for user in [ALI, BERK] {
        for missing in d.machine.missing_sessions(user.into()) {
            claim(d, devices.iter().find(|t| curve(t) == missing).unwrap(), false);
        }
    }
    let (id, body) = (format!("m{number}"), format!("{from} cihazından {number}"));
    let item = Item {
        kind: ItemKind::Message,
        conversation_id: SOHBET.into(),
        id: id.clone(),
        body: body.clone(),
        sent_at_ms: number as i64,
    };
    Sent { from, id, body, wire: d.machine.seal(peer.into(), item, None).unwrap() }
}

fn hostile(count: usize, steps: Vec<Step>) -> Result<(), TestCaseError> {
    let mut devices = devices(count);
    let (mut sent, mut read): (Vec<Sent>, BTreeSet<(usize, usize)>) = Default::default();
    for step in steps {
        match step {
            Step::Send(from) => sent.push(send(&devices, from % count, sent.len())),
            Step::Deliver(index, to) if !sent.is_empty() => {
                let (at, to) = (index.index(sent.len()), to % count);
                let (m, d) = (&sent[at], &devices[to]);
                let sender = devices[m.from].user;
                let opened = d.machine.open(sender.into(), Some(SOHBET.into()), Some(m.id.clone()), m.wire.clone());
                if let Ok(item) = opened {
                    prop_assert_eq!(&item.body, &m.body);
                    prop_assert_eq!(&item.id, &m.id);
                    prop_assert_eq!(item.sender_device, curve(&devices[m.from]));
                    prop_assert!(m.from != to, "kendi zarfını okudu");
                    prop_assert!(read.insert((at, to)), "aynı mesaj iki kez okundu");
                }
            }
            Step::Deliver(..) => {}
            Step::Restart(d) => {
                let d = &mut devices[d % count];
                d.saved = d.machine.export_state(KEY.to_vec()).unwrap();
                d.machine = CryptoMachine::restore(d.saved.clone(), KEY.to_vec()).unwrap();
            }
            Step::Rollback(d) => {
                let index = d % count;
                let peers: Vec<_> = [ALI, BERK].map(|u| devices[index].machine.devices_of(u.into())).to_vec();
                // Yalnızca güven kurulduktan sonra alınmış yedek anlamlıdır.
                let old = CryptoMachine::restore(devices[index].saved.clone(), KEY.to_vec()).unwrap();
                if [ALI, BERK].map(|u| old.devices_of(u.into())).to_vec() == peers {
                    devices[index].machine = old;
                    read.retain(|(_, to)| *to != index);
                }
            }
            Step::NewSession(a, b, fallback) => {
                let (a, b) = (a % count, b % count);
                if a != b {
                    claim(&devices[a], &devices[b], fallback);
                }
            }
        }
    }
    Ok(())
}

/// Kuyruk sırası korunuyor ve kayıp yoksa, araya ne girerse girsin her mesaj okunur.
fn honest(count: usize, steps: Vec<(usize, bool)>) -> Result<(), TestCaseError> {
    let devices = devices(count);
    let mut sent: Vec<Sent> = Vec::new();
    let mut next = vec![0; count];
    let mut drain = |to: usize, sent: &[Sent]| -> Result<(), TestCaseError> {
        for m in &sent[next[to]..] {
            if m.from != to {
                let sender = devices[m.from].user.into();
                let opened = devices[to].machine.open(sender, Some(SOHBET.into()), Some(m.id.clone()), m.wire.clone());
                prop_assert_eq!(opened.map(|o| o.body).map_err(|e| e.to_string()), Ok(m.body.clone()));
            }
        }
        next[to] = sent.len();
        Ok(())
    };
    for (d, sends) in steps {
        if sends {
            sent.push(send(&devices, d % count, sent.len()));
        } else {
            drain(d % count, &sent)?;
        }
    }
    (0..count).try_for_each(|d| drain(d, &sent))
}

/// Her adım gerçek anahtar üretir; CI'da az, uzun koşuda `PROPTEST_CASES` kadar.
fn cases() -> u32 {
    std::env::var("PROPTEST_CASES").ok().and_then(|n| n.parse().ok()).unwrap_or(48)
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, cases: cases(), ..ProptestConfig::default() })]

    #[test]
    fn iki_cihaz_kotu_sunucu(steps in prop::collection::vec(step(), 1..60)) {
        hostile(2, steps)?;
    }

    #[test]
    fn uc_cihaz_kotu_sunucu(steps in prop::collection::vec(step(), 1..60)) {
        hostile(3, steps)?;
    }

    #[test]
    fn iki_cihaz_sirali_teslim(steps in prop::collection::vec((0usize..2, any::<bool>()), 1..60)) {
        honest(2, steps)?;
    }

    #[test]
    fn uc_cihaz_sirali_teslim(steps in prop::collection::vec((0usize..3, any::<bool>()), 1..60)) {
        honest(3, steps)?;
    }
}
