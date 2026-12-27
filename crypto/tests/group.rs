use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use mimir_crypto::{
    group_header, is_sealed, ClaimedPackage, CryptoError, CryptoMachine, DirectoryDevice,
    GroupChange, GroupDevice, GroupError, GroupMachine, Item, ItemKind, LeafStatus, OutgoingCommit,
    StatePart,
};

const GRUP: &str = "dddddddd-0000-0000-0000-000000000004";
const KEY: [u8; 32] = [7; 32];

struct Dev {
    user: String,
    m: Arc<CryptoMachine>,
    g: Arc<GroupMachine>,
    disk: BTreeMap<String, String>,
}

impl Dev {
    fn new(user: &str) -> Self {
        let m = CryptoMachine::create(user.into());
        Dev { user: user.into(), g: GroupMachine::create(m.clone()), m, disk: BTreeMap::new() }
    }

    fn id(&self) -> GroupDevice {
        GroupDevice { user_id: self.user.clone(), curve25519: self.m.identity_keys().curve25519 }
    }

    fn entry(&self) -> DirectoryDevice {
        let keys = self.m.identity_keys();
        DirectoryDevice {
            curve25519: keys.curve25519,
            ed25519: keys.ed25519,
            signature: self.m.registration_signature(),
            approved_by: None,
        }
    }

    fn save(&mut self) {
        let changes = self.g.changes(KEY.to_vec()).unwrap();
        for part in changes.parts {
            match part.value {
                Some(v) => self.disk.insert(part.name, v),
                None => self.disk.remove(&part.name),
            };
        }
        self.g.changes_saved(changes.revision);
    }

    /// Kaydedilmemiş her şey kaybolur.
    fn crash(&mut self) {
        let parts = self.disk.iter().map(|(n, v)| StatePart { name: n.clone(), value: Some(v.clone()) });
        self.g = GroupMachine::restore(self.m.clone(), parts.collect(), KEY.to_vec()).unwrap();
    }

    fn package(&mut self, last_resort: bool) -> ClaimedPackage {
        if last_resort {
            self.g.rotate_key_packages(true).unwrap();
        } else {
            self.g.generate_key_packages(1).unwrap();
        }
        self.save();
        let fresh = self.g.unpublished_key_packages();
        self.g.mark_key_packages_published(fresh.iter().map(|p| p.id.clone()).collect());
        self.save();
        let content = fresh.last().unwrap().content.clone();
        let GroupDevice { user_id, curve25519 } = self.id();
        ClaimedPackage { user_id, curve25519, content }
    }

    fn seal(&mut self, id: &str, body: &str) -> Result<String, GroupError> {
        let wire = self.g.seal(item(id, body))?;
        self.save();
        Ok(wire)
    }

    fn open(&mut self, from: &str, id: &str, wire: &str) -> Result<String, GroupError> {
        let opened = self.g.open(from.into(), GRUP.into(), id.into(), wire.into())?;
        self.save();
        Ok(opened.body)
    }

    fn change(&mut self, add: Vec<ClaimedPackage>, remove: Vec<GroupDevice>, left: &[&str]) -> OutgoingCommit {
        let left = left.iter().map(|u| u.to_string()).collect();
        let out = self.g.prepare_change("c".into(), GRUP.into(), add, remove, left).unwrap();
        self.save();
        out
    }

    fn accept(&mut self, out: &OutgoingCommit) -> GroupChange {
        let change = self.g.commit_accepted(GRUP.into(), out.id.clone()).unwrap();
        self.save();
        change
    }

    fn apply(&mut self, out: &OutgoingCommit) -> Result<Option<GroupChange>, GroupError> {
        let r = self.g.apply_commit(GRUP.into(), out.generation, out.epoch, out.commit.clone());
        self.save();
        r
    }

    fn join(&mut self, out: &OutgoingCommit) -> Result<GroupChange, GroupError> {
        let r = self.g.join(GRUP.into(), out.generation, out.welcome.clone().unwrap());
        self.save();
        r
    }

    fn epoch(&self) -> Option<(u32, u64)> {
        self.g.epoch(GRUP.into()).map(|e| (e.generation, e.epoch))
    }
}

fn item(id: &str, body: &str) -> Item {
    Item {
        kind: ItemKind::Message,
        conversation_id: GRUP.into(),
        id: id.into(),
        body: body.into(),
        sent_at_ms: 1,
    }
}

fn user(n: usize) -> String {
    format!("aaaaaaaa-0000-0000-0000-{n:012}")
}

/// Herkes herkesi tanır ve güvenir.
fn introduce(devs: &[Dev]) {
    let mut directory: BTreeMap<String, Vec<DirectoryDevice>> = BTreeMap::new();
    for d in devs {
        directory.entry(d.user.clone()).or_default().push(d.entry());
    }
    for d in devs {
        for (user, list) in &directory {
            d.m.update_directory(user.clone(), list.clone());
            for known in d.m.devices_of(user.clone()) {
                d.m.trust_device(user.clone(), known.curve25519).unwrap();
            }
        }
    }
}

fn people(count: usize) -> Vec<Dev> {
    let devs: Vec<_> = (0..count).map(|n| Dev::new(&user(n))).collect();
    introduce(&devs);
    devs
}

/// İlk cihaz grubu kurar, kalanlar davetle girer.
fn group(count: usize) -> Vec<Dev> {
    let mut devs = people(count);
    let packages = devs[1..].iter_mut().map(|d| d.package(false)).collect();
    let out = devs[0].g.prepare_create("k".into(), GRUP.into(), 1, packages).unwrap();
    devs[0].save();
    devs[0].accept(&out);
    for d in &mut devs[1..] {
        d.join(&out).unwrap();
    }
    devs
}

#[test]
fn herkes_okur_sunucu_okuyamaz() {
    let mut d = group(3);
    let wire = d[0].seal("M1", "gizli söz").unwrap();
    assert!(is_sealed(&wire) && !wire.contains("gizli"));
    let header = group_header(&wire).unwrap();
    assert_eq!((header.generation, header.epoch), (1, 1));
    let from = d[0].user.clone();
    for x in &mut d[1..] {
        assert_eq!(x.open(&from.to_uppercase(), "m1", &wire).unwrap(), "gizli söz");
        // İkinci kez çözülemez, sohbeti de bozmaz.
        assert_eq!(x.open(&from, "m1", &wire), Err(GroupError::DecryptionFailed));
    }
    assert_eq!(d[0].open(&from, "m1", &wire), Err(GroupError::OwnMessage));
    let reply = d[2].seal("m2", "cevap").unwrap();
    let from = d[2].user.clone();
    assert_eq!(d[1].open(&from, "m2", &reply).unwrap(), "cevap");
    assert!(d[1].g.is_encrypted(GRUP.into()));
}

#[test]
fn birebir_makine_grup_zarfini_kabul_etmez() {
    let mut d = group(2);
    let wire = d[0].seal("m1", "x").unwrap();
    let r = d[1].m.open(d[0].user.clone(), Some(GRUP.into()), Some("m1".into()), wire);
    assert!(matches!(r, Err(CryptoError::InvalidMessage)));
}

#[test]
fn sunucu_mesaji_baskasina_ya_da_baska_yere_yazamaz() {
    let mut d = group(3);
    let wire = d[0].seal("m1", "x").unwrap();
    let (ali, cem) = (d[0].user.clone(), d[2].user.clone());
    assert_eq!(d[1].open(&cem, "m1", &wire), Err(GroupError::ContextMismatch));
    assert_eq!(d[1].open(&ali, "m2", &wire), Err(GroupError::ContextMismatch));
    let other = d[1].g.open(ali.clone(), user(9), "m1".into(), wire.clone());
    assert_eq!(other.unwrap_err(), GroupError::NoGroup);
    // Başlıktaki dönem ve kuşak da şifreli gövdeyle tutmalı.
    let body = wire.rsplit(':').next().unwrap();
    for (header, error) in [
        ("1:0", GroupError::ContextMismatch),
        ("1:2", GroupError::MissedCommits),
        ("2:1", GroupError::MissedCommits),
        ("0:1", GroupError::BeforeJoin),
    ] {
        assert_eq!(d[1].open(&ali, "m1", &format!("mimir-e2ee:g1:{header}:{body}")), Err(error));
    }
    // Hatalı denemeler anahtarı tüketmedi.
    assert_eq!(d[1].open(&ali, "m1", &wire).unwrap(), "x");
}

#[test]
fn cikarilan_yenisini_yeni_gelen_eskisini_okuyamaz() {
    let mut d = group(4);
    let ali = d[0].user.clone();
    let before = d[0].seal("m1", "eski").unwrap();
    let gone = d[3].id();
    let gone_user = gone.user_id.clone();
    let out = d[0].change(vec![], vec![gone.clone()], &[&gone_user]);
    let change = d[0].accept(&out);
    assert_eq!((change.removed.clone(), change.users_removed.clone()), (vec![gone.clone()], vec![gone_user.clone()]));
    for n in 1..3 {
        let seen = d[n].apply(&out).unwrap().unwrap();
        assert_eq!(seen.by, d[0].id());
        assert_eq!((seen.removed, seen.users_removed), (vec![gone.clone()], vec![gone_user.clone()]));
    }
    let after = d[0].seal("m2", "yeni").unwrap();
    // Çıkarılan cihaz commit'i görmezden gelse de okuyamaz.
    assert_eq!(d[3].open(&ali, "m2", &after), Err(GroupError::MissedCommits));
    let body = after.rsplit(':').next().unwrap();
    assert_eq!(d[3].open(&ali, "m2", &format!("mimir-e2ee:g1:1:1:{body}")), Err(GroupError::ContextMismatch));
    assert!(d[3].apply(&out).unwrap().unwrap().removed_me);
    assert_eq!(d[3].open(&ali, "m1", &before), Err(GroupError::NoGroup));
    assert!(d[3].g.is_encrypted(GRUP.into()));

    // Geç gelen eski dönem mesajını kalanlar okur, yeni gelen okuyamaz.
    let mut deniz = Dev::new(&user(8));
    d.push(Dev::new(&user(8)));
    std::mem::swap(d.last_mut().unwrap(), &mut deniz);
    introduce(&d);
    let package = d[4].package(false);
    let out = d[1].change(vec![package], vec![], &[]);
    d[1].accept(&out);
    assert_eq!(d[2].apply(&out).unwrap().unwrap().users_added, vec![user(8)]);
    let joined = d[4].join(&out).unwrap();
    assert!(joined.joined && !joined.reset);
    assert_eq!(joined.users_added.len(), 4);
    assert_eq!(d[2].open(&ali, "m1", &before).unwrap(), "eski");
    assert_eq!(d[2].open(&ali, "m2", &after).unwrap(), "yeni");
    assert!(d[4].open(&ali, "m1", &before).is_err());
    assert!(d[4].open(&ali, "m2", &after).is_err());
}

#[test]
fn ayni_anda_iki_commit_biri_kazanir() {
    let mut d = group(3);
    let kaybeden = d[1].change(vec![], vec![], &[]);
    let kazanan = d[0].change(vec![], vec![], &[]);
    assert_eq!(d[1].seal("m", "x"), Err(GroupError::CommitPending));
    let twice = d[1].g.prepare_change("c2".into(), GRUP.into(), vec![], vec![], vec![]);
    assert_eq!(twice.unwrap_err(), GroupError::CommitPending);
    d[0].accept(&kazanan);
    // Kaybeden 409 almadan önce kazananı görebilir; kendi commit'i düşer.
    d[1].apply(&kazanan).unwrap().unwrap();
    assert!(d[1].g.pending_commit(GRUP.into()).is_none());
    d[2].apply(&kazanan).unwrap().unwrap();
    assert_eq!(d[2].apply(&kazanan), Ok(None));
    assert!(d[2].apply(&OutgoingCommit { epoch: 2, ..kaybeden }).is_err());
    let yeniden = d[1].change(vec![], vec![], &[]);
    d[1].accept(&yeniden);
    assert_eq!(d[0].epoch(), Some((1, 2)));
    d[0].apply(&yeniden).unwrap();
    let wire = d[1].seal("m2", "tamam").unwrap();
    let from = d[1].user.clone();
    assert_eq!(d[0].open(&from, "m2", &wire).unwrap(), "tamam");
    assert_eq!(d[2].open(&from, "m2", &wire), Err(GroupError::MissedCommits));
    d[2].apply(&yeniden).unwrap();
    assert_eq!(d[2].open(&from, "m2", &wire).unwrap(), "tamam");
}

#[test]
fn reddedilen_commit_anahtari_yinelemez() {
    let mut d = group(2);
    let ilk = d[0].change(vec![], vec![], &[]);
    d[0].g.commit_rejected(GRUP.into()).unwrap();
    d[0].save();
    let ikinci = d[0].change(vec![], vec![], &[]);
    assert_ne!(ilk.commit, ikinci.commit);
    d[0].accept(&ikinci);
    d[1].apply(&ikinci).unwrap().unwrap();
    let wire = d[0].seal("m", "x").unwrap();
    let from = d[0].user.clone();
    assert_eq!(d[1].open(&from, "m", &wire).unwrap(), "x");
}

#[test]
fn cokme_anahtar_yineletmez_ve_commit_surer() {
    let mut d = group(3);
    let from = d[0].user.clone();
    // Yazıldı ama gönderilemeden çöktü: sonraki mesaj başka anahtar kullanır.
    let kayip = d[0].seal("m1", "bir").unwrap();
    d[0].crash();
    let sonra = d[0].seal("m2", "iki").unwrap();
    assert_eq!(d[1].open(&from, "m2", &sonra).unwrap(), "iki");
    assert_eq!(d[1].open(&from, "m1", &kayip).unwrap(), "bir");

    // Commit gönderildi, yanıt gelmeden çöktü; sunucu kabul etmişti.
    let out = d[0].change(vec![], vec![], &[]);
    d[0].crash();
    assert_eq!(d[0].g.pending_conversations(), vec![GRUP.to_string()]);
    assert_eq!(d[0].g.pending_commit(GRUP.into()), Some(out.clone()));
    let own = d[0].apply(&out).unwrap().unwrap();
    assert_eq!(own.by, d[0].id());
    d[1].apply(&out).unwrap();
    d[1].crash();
    let wire = d[0].seal("m3", "üç").unwrap();
    assert_eq!(d[1].open(&from, "m3", &wire).unwrap(), "üç");
}

#[test]
fn onaysiz_ya_da_silinmis_cihaz_varken_yazilamaz() {
    let mut d = group(3);
    let berk = d[1].user.clone();
    let uyeler: Vec<_> = d.iter().map(|x| x.user.clone()).collect();
    // Berk'in cihazı rehberden silindi.
    d[0].m.update_directory(berk.clone(), vec![]);
    assert_eq!(d[0].seal("m", "x"), Err(GroupError::StaleDevice));
    let plan = d[0].g.plan(GRUP.into(), uyeler.clone(), vec![]).unwrap();
    assert_eq!(plan.remove, vec![d[1].id()]);

    // Berk yeni cihaz aldı: onaylanmadan gruba eklenemez.
    let mut yeni = Dev::new(&berk);
    d[0].m.update_directory(berk.clone(), vec![yeni.entry()]);
    let package = yeni.package(false);
    let r = d[0].g.prepare_change("c".into(), GRUP.into(), vec![package.clone()], vec![], vec![]);
    assert_eq!(r.unwrap_err(), GroupError::UntrustedDevice);
    assert!(d[0].g.plan(GRUP.into(), uyeler.clone(), vec![]).unwrap().add.is_empty());
    d[0].m.trust_device(berk.clone(), yeni.id().curve25519).unwrap();
    let plan = d[0].g.plan(GRUP.into(), uyeler, vec![]).unwrap();
    assert_eq!(plan.add, vec![yeni.id()]);

    // Cem yeni cihazı tanımıyor: değişikliği görür ama onaylayana kadar yazamaz ve okuyamaz.
    let out = d[0].change(vec![package], plan.remove, &[]);
    let change = d[0].accept(&out);
    assert!(change.users_added.is_empty() && change.users_removed.is_empty());
    d[2].apply(&out).unwrap().unwrap();
    assert_eq!(d[2].seal("m", "x"), Err(GroupError::StaleDevice));
    d[2].m.update_directory(berk.clone(), vec![yeni.entry()]);
    assert_eq!(d[2].seal("m", "x"), Err(GroupError::UntrustedDevice));
    let waiting = d[2].g.members(GRUP.into()).unwrap();
    assert_eq!(waiting.iter().filter(|l| l.status == LeafStatus::Waiting).count(), 1);
    for x in [&d[0], &d[2]] {
        yeni.m.update_directory(x.user.clone(), vec![x.entry()]);
    }
    yeni.join(&out).unwrap();
    let wire = yeni.seal("m5", "yeni telefon").unwrap();
    assert_eq!(d[2].open(&berk, "m5", &wire), Err(GroupError::UntrustedDevice));
    d[2].m.trust_device(berk.clone(), yeni.id().curve25519).unwrap();
    assert_eq!(d[2].open(&berk, "m5", &wire).unwrap(), "yeni telefon");
    d[2].seal("m6", "x").unwrap();
}

#[test]
fn sunucu_baska_paket_ya_da_davet_sokamaz() {
    let mut d = people(3);
    let araci = &mut Dev::new(&user(1));
    // Sunucunun kendi cihazı: Berk'in kimliğiyle sunulsa da imza tutmaz.
    let mut sahte = araci.package(false);
    sahte.curve25519 = d[1].id().curve25519;
    let cem = d[2].package(false);
    let karisik = ClaimedPackage { curve25519: d[1].id().curve25519, user_id: user(1), ..cem.clone() };
    for package in [sahte, karisik] {
        let r = d[0].g.prepare_create("k".into(), GRUP.into(), 1, vec![package]);
        assert_eq!(r.unwrap_err(), GroupError::InvalidPackage);
    }
    // Tanınmayan birinin kurduğu grup kabul edilmez, davet de tüketilmez.
    let yabanci = Dev::new(&user(7));
    yabanci.m.update_directory(user(2), vec![d[2].entry()]);
    let out = yabanci.g.prepare_create("k".into(), GRUP.into(), 1, vec![cem]).unwrap();
    assert_eq!(d[2].join(&out).unwrap_err(), GroupError::UnknownDevice);
    assert_eq!(d[1].join(&out).unwrap_err(), GroupError::NotForThisDevice);
    let baska = d[2].g.join(user(9), 1, out.welcome.clone().unwrap());
    assert_eq!(baska.unwrap_err(), GroupError::ContextMismatch);
    assert_eq!(d[2].g.join(GRUP.into(), 2, out.welcome.clone().unwrap()).unwrap_err(), GroupError::ContextMismatch);
    d[2].m.update_directory(user(7), vec![yabanci.entry()]);
    d[2].join(&out).unwrap();
}

#[test]
fn eski_kusaga_donulemez_disaridan_kurulamaz() {
    let mut d = group(3);
    // Cem çıkarılır, sonra grubu "baştan kurar"; kalanlar kabul etmez.
    let cem = d[2].user.clone();
    let out = d[0].change(vec![], vec![], &[&cem]);
    d[0].accept(&out);
    d[1].apply(&out).unwrap();
    let paket = d[1].package(false);
    let yeni = d[2].g.prepare_create("k2".into(), GRUP.into(), 2, vec![paket]).unwrap();
    assert_eq!(d[1].join(&yeni).unwrap_err(), GroupError::Rejected);

    // Üyenin kurduğu yeni kuşak kabul edilir; eskisi bir daha açılmaz.
    let paket = d[1].package(false);
    let kur = d[0].g.prepare_create("k3".into(), GRUP.into(), 2, vec![paket]).unwrap();
    d[0].save();
    let eski = d[0].epoch();
    d[0].crash();
    assert_eq!(d[0].epoch(), eski);
    assert!(d[0].accept(&kur).reset);
    assert!(d[1].join(&kur).unwrap().reset);
    assert_eq!(d[1].join(&kur).unwrap_err(), GroupError::AlreadyMember);
    let again = d[1].g.prepare_create("k4".into(), GRUP.into(), 2, vec![]);
    assert_eq!(again.unwrap_err(), GroupError::AlreadyMember);
    assert_eq!(d[1].apply(&out), Ok(None));
}

#[test]
fn durumunu_yitiren_cihaz_ayni_commitle_yeniden_girer() {
    let mut d = group(3);
    let uyeler: Vec<_> = d.iter().map(|x| x.user.clone()).collect();
    d[2].g.mark_rejoining(GRUP.into());
    assert_eq!(d[2].seal("m", "x"), Err(GroupError::NoGroup));
    let berk = d[2].id();
    let plan = d[0].g.plan(GRUP.into(), uyeler, vec![berk.curve25519.clone()]).unwrap();
    assert_eq!((&plan.add, &plan.remove), (&vec![berk.clone()], &vec![berk.clone()]));
    let paket = d[2].package(true);
    let out = d[0].change(vec![paket], plan.remove, &[]);
    let change = d[0].accept(&out);
    assert!(change.users_added.is_empty() && change.users_removed.is_empty());
    d[1].apply(&out).unwrap();
    d[2].join(&out).unwrap();
    // Yedek paketle giren cihaz anahtarını hemen yeniler.
    let uyeler: Vec<_> = d.iter().map(|x| x.user.clone()).collect();
    assert!(d[2].g.plan(GRUP.into(), uyeler, vec![]).unwrap().refresh);
    let wire = d[2].seal("m1", "döndüm").unwrap();
    assert_eq!(d[1].open(&berk.user_id, "m1", &wire).unwrap(), "döndüm");
}

#[test]
fn eski_davet_yeniden_oynatilamaz() {
    let mut d = people(3);
    let yedek = d[1].package(true);
    let ucuncu = d[2].package(false);
    let kurulus = d[0].g.prepare_create("k".into(), GRUP.into(), 1, vec![yedek]).unwrap();
    d[0].save();
    d[0].accept(&kurulus);
    d[1].join(&kurulus).unwrap();
    d[1].seal("M1", "bir").unwrap();

    // Aynı davet mesaj sırasını baştan başlatırdı: ne bırakınca ne yeniden katılırken.
    d[1].g.mark_rejoining(GRUP.into());
    assert_eq!(d[1].join(&kurulus), Err(GroupError::Rejected));
    d[1].g.forget(GRUP.into());
    d[1].save();
    d[1].crash();
    assert_eq!(d[1].join(&kurulus), Err(GroupError::Rejected));

    let bir = d[1].id();
    let yeni = d[1].package(false);
    let donus = d[0].change(vec![yeni, ucuncu], vec![bir], &[]);
    d[0].accept(&donus);
    d[1].join(&donus).unwrap();
    let wire = d[1].seal("M2", "iki").unwrap();
    let from = d[1].user.clone();
    assert_eq!(d[0].open(&from, "M2", &wire).unwrap(), "iki");
}

#[test]
fn sunucuda_yedek_kalmadiysa_yenisi_uretilir() {
    let mut d = Dev::new(&user(0));
    let ilk = d.package(true);
    d.g.rotate_key_packages(true).unwrap();
    assert!(d.g.unpublished_key_packages().is_empty());
    d.g.rotate_key_packages(false).unwrap();
    d.g.rotate_key_packages(false).unwrap();
    let yeni = d.g.unpublished_key_packages();
    assert!(yeni.len() == 1 && yeni[0].content != ilk.content);
}

#[test]
fn saklanan_durum_sifreli_ve_degistirilemez() {
    let mut d = group(2);
    let parts = |disk: &BTreeMap<String, String>| -> Vec<StatePart> {
        disk.iter().map(|(n, v)| StatePart { name: n.clone(), value: Some(v.clone()) }).collect()
    };
    d[0].package(false);
    let all = parts(&d[0].disk);
    let user = d[0].user.clone();
    assert!(all.iter().all(|p| !p.value.as_ref().unwrap().contains(&user)));
    let restore = |parts, key: &[u8]| GroupMachine::restore(d[0].m.clone(), parts, key.to_vec()).err();
    assert_eq!(restore(all.clone(), &KEY), None);
    assert_eq!(restore(all.clone(), &[1; 32]), Some(GroupError::InvalidState));
    assert_eq!(restore(all.clone(), &[1; 5]), Some(GroupError::InvalidKey));
    // Parçalar birbirinin yerine konamaz.
    let mut swapped = all.clone();
    let (a, b) = (swapped[0].value.clone(), swapped[1].value.clone());
    (swapped[0].value, swapped[1].value) = (b, a);
    assert_eq!(restore(swapped, &KEY), Some(GroupError::InvalidState));
    for cut in [0, 3, 40] {
        let mut broken = all.clone();
        broken[0].value.as_mut().unwrap().truncate(cut);
        assert_eq!(restore(broken, &KEY), Some(GroupError::InvalidState));
    }
    // Değişen parça yoksa yazılacak bir şey de yoktur.
    assert!(d[0].g.changes(KEY.to_vec()).unwrap().parts.is_empty());
}

struct Rng(u64);

impl Rng {
    fn next(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % bound
    }
}

#[test]
fn bozuk_girdi_paniklemez() {
    let mut d = group(3);
    let wire = d[0].seal("m1", "x").unwrap();
    let out = d[0].change(vec![], vec![], &[]);
    let paket = d[2].package(false);
    let deniz = Dev::new(&user(8));
    deniz.m.update_directory(user(2), vec![d[2].entry()]);
    let davet = deniz.g.prepare_create("k".into(), user(9), 1, vec![paket.clone()]).unwrap().welcome.unwrap();
    let from = d[0].user.clone();
    let body = wire.rsplit(':').next().unwrap().to_string();

    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..1500 {
        for source in [&body, &out.commit, &davet, &paket.content] {
            let mut bytes = source.clone().into_bytes();
            for _ in 0..1 + rng.next(3) {
                let at = rng.next(bytes.len());
                match rng.next(4) {
                    0 => bytes.truncate(at.max(1)),
                    1 => bytes[at] = b"ABCxyz019+/"[rng.next(11)],
                    2 => bytes.insert(at, b'A'),
                    _ => drop(bytes.remove(at)),
                }
                if bytes.is_empty() {
                    bytes.push(b'A');
                }
            }
            let text = String::from_utf8(bytes).unwrap();
            if text == *source {
                continue;
            }
            let g = &d[1].g;
            let (id, m) = (GRUP.to_string(), "m1".to_string());
            assert!(g.open(from.clone(), id.clone(), m, format!("mimir-e2ee:g1:1:1:{text}")).is_err());
            // Base64'ün son karakterindeki artık bitler farklı metni aynı bayta götürebilir.
            assert!(!matches!(g.apply_commit(id.clone(), 1, 1, text.clone()), Ok(Some(_))) || text.len() == source.len());
            let _ = d[2].g.join(user(9), 1, text.clone());
            let claimed = ClaimedPackage { content: text, ..paket.clone() };
            let _ = deniz.g.prepare_create("k".into(), user(6), 1, vec![claimed]);
            let _ = deniz.g.commit_rejected(user(6));
        }
    }
    for text in ["", ":", "1:1:", "1:1", "x:1:AA", "1:-1:AA", "99999999999:1:AA", "1:1:é", "1:1:AA:BB"] {
        assert!(d[1].open(&from, "m1", &format!("mimir-e2ee:g1:{text}")).is_err(), "{text}");
    }
    assert!(d[1].open(&from, "m1", &format!("mimir-e2ee:g1:1:1:{}", "A".repeat(3 << 20))).is_err());
    assert_eq!(d[1].open(&from, "m1", &wire).unwrap(), "x");
    d[1].apply(&out).unwrap().unwrap();
}

enum Event {
    Commit(OutgoingCommit),
    Message { from: String, curve: String, id: String, wire: String, readers: BTreeSet<String> },
}

struct Server {
    epoch: u64,
    roster: BTreeSet<String>,
    log: Vec<Event>,
}

impl Server {
    fn post(&mut self, out: &OutgoingCommit) -> bool {
        if out.epoch != self.epoch {
            return false;
        }
        self.epoch += 1;
        for d in &out.removed {
            self.roster.remove(&d.curve25519);
        }
        self.roster.extend(out.added.iter().map(|d| d.curve25519.clone()));
        self.log.push(Event::Commit(out.clone()));
        true
    }
}

/// Bir cihazın kaydın bir parçasını okuması: commit'ler önce, mesajlar karışık ve yinelenmiş.
fn sync(dev: &mut Dev, cursor: &mut usize, server: &Server, rng: &mut Rng, read: &mut usize) {
    let me = dev.id();
    let mut commits = 0;
    let mut messages = Vec::new();
    while *cursor < server.log.len() && commits < 3 {
        match &server.log[*cursor] {
            Event::Commit(out) => {
                if dev.epoch().is_some() {
                    dev.apply(out).unwrap();
                }
                if out.added.contains(&me) {
                    messages.clear();
                    dev.join(out).unwrap();
                }
                commits += 1;
            }
            Event::Message { from, curve, id, wire, readers } => {
                if readers.contains(&me.curve25519) && *curve != me.curve25519 {
                    messages.push((from, id, wire));
                } else if *curve != me.curve25519 {
                    assert!(dev.open(from, id, wire).is_err(), "üye olmayan okudu");
                }
            }
        }
        *cursor += 1;
    }
    if dev.epoch().is_none() {
        return;
    }
    for n in (1..messages.len()).rev() {
        messages.swap(n, rng.next(n + 1));
    }
    for (from, id, wire) in messages {
        assert_eq!(dev.open(from, id, wire).as_deref(), Ok(id.as_str()));
        *read += 1;
        if rng.next(4) == 0 {
            assert_eq!(dev.open(from, id, wire), Err(GroupError::DecryptionFailed));
        }
    }
}

fn scenario(seed: u64) -> (usize, usize) {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let users = 2 + rng.next(7);
    let mut devs = Vec::new();
    for n in 0..users {
        for _ in 0..1 + rng.next(3) {
            devs.push(Dev::new(&user(n)));
        }
    }
    introduce(&devs);
    let mut cursors = vec![0; devs.len()];
    let mut server = Server { epoch: 0, roster: BTreeSet::from([devs[0].id().curve25519]), log: vec![] };
    let packages = devs[1..].iter_mut().map(|d| d.package(rng.next(3) == 0)).collect();
    let out = devs[0].g.prepare_create("k".into(), GRUP.into(), 1, packages).unwrap();
    devs[0].save();
    assert!(server.post(&out));
    devs[0].accept(&out);
    let (mut read, mut lost) = (0, 0);

    for step in 0..60 {
        let n = rng.next(devs.len());
        match rng.next(10) {
            0..=3 => {
                let id = format!("m{step}");
                if let Ok(wire) = devs[n].seal(&id, &id) {
                    let me = devs[n].id();
                    // Sunucu eski dönemi reddeder; istemci eşitleyip yeniden şifreler.
                    if group_header(&wire).unwrap().epoch == server.epoch && server.roster.contains(&me.curve25519) {
                        let readers = server.roster.clone();
                        server.log.push(Event::Message { from: me.user_id, curve: me.curve25519, id, wire, readers });
                    }
                }
            }
            4 | 5 => {
                let has = devs[n].epoch().is_some() && devs[n].g.pending_commit(GRUP.into()).is_none();
                if !has {
                    continue;
                }
                let t = rng.next(devs.len());
                let target = devs[t].id();
                let inside = devs[n].g.members(GRUP.into()).unwrap().iter().any(|l| l.curve25519 == target.curve25519);
                let (mut add, mut remove) = (vec![], vec![]);
                if t != n && (!inside || rng.next(3) == 0) {
                    add.push(devs[t].package(false));
                }
                if t != n && inside {
                    remove.push(target);
                }
                devs[n].change(add, remove, &[]);
            }
            6 | 7 => {
                let Some(out) = devs[n].g.pending_commit(GRUP.into()) else { continue };
                if server.post(&out) {
                    if rng.next(2) == 0 {
                        devs[n].accept(&out);
                    } else {
                        lost += 1;
                        devs[n].crash();
                    }
                } else if rng.next(2) == 0 {
                    // Sunucuda bizimki duruyor olabilir; gerçek istemci önce kaydı okur.
                    sync(&mut devs[n], &mut cursors[n], &server, &mut rng, &mut read);
                }
            }
            8 => devs[n].crash(),
            _ => sync(&mut devs[n], &mut cursors[n], &server, &mut rng, &mut read),
        }
    }
    for (dev, cursor) in devs.iter_mut().zip(&mut cursors) {
        while *cursor < server.log.len() {
            sync(dev, cursor, &server, &mut rng, &mut read);
        }
        let inside = server.roster.contains(&dev.id().curve25519);
        assert_eq!(dev.epoch(), inside.then_some((1, server.epoch)));
        if inside {
            let tree: BTreeSet<_> = dev.g.members(GRUP.into()).unwrap().into_iter().map(|l| l.curve25519).collect();
            assert_eq!(tree, server.roster);
        }
    }
    (read, lost)
}

#[test]
fn rastgele_siralar() {
    let rounds: u64 = std::env::var("MIMIR_GROUP_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(40);
    let (mut read, mut lost) = (0, 0);
    for seed in 1..=rounds {
        let (r, l) = std::panic::catch_unwind(|| scenario(seed)).unwrap_or_else(|_| panic!("tohum {seed}"));
        read += r;
        lost += l;
    }
    assert!(read > 100 && lost > 5, "senaryo boş: {read} mesaj, {lost} kayıp yanıt");
}

/// Ölçüm: cargo test --release --test group -- --ignored --nocapture elli
#[test]
#[ignore]
fn elli_uye_olcumu() {
    for (label, count) in [("50 cihaz", 50), ("150 cihaz", 150)] {
        let mut d = people(count);
        let packages: Vec<_> = d[1..].iter_mut().map(|x| x.package(false)).collect();
        println!("== {label}; paket {} B", packages[0].content.len());
        let t = Instant::now();
        let out = d[0].g.prepare_create("k".into(), GRUP.into(), 1, packages).unwrap();
        d[0].save();
        println!("kurma {:?}; commit {} B, davet {} B", t.elapsed(), out.commit.len(), out.welcome.as_ref().unwrap().len());
        d[0].accept(&out);
        let t = Instant::now();
        d[1].join(&out).unwrap();
        println!("katılma {:?}", t.elapsed());
        // Kalanı karesel sürer; kalabalık ağaçta iki cihaz yeter.
        let count = if count > 50 { 3 } else { count };
        d.truncate(count);
        for x in &mut d[2..] {
            x.join(&out).unwrap();
        }
        let from = d[0].user.clone();
        let t = Instant::now();
        let mut wires = Vec::new();
        for n in 0..50 {
            wires.push(d[0].seal(&n.to_string(), "Akşam geliyor musunuz?").unwrap());
        }
        println!("yazma+kaydetme {:?}/mesaj, {} B", t.elapsed() / 50, wires[0].len());
        let t = Instant::now();
        for (n, wire) in wires.iter().enumerate() {
            d[1].open(&from, &n.to_string(), wire).unwrap();
        }
        println!("okuma+kaydetme {:?}/mesaj", t.elapsed() / 50);
        for n in 0..count {
            let t = Instant::now();
            let out = d[n].change(vec![], vec![], &[]);
            let made = t.elapsed();
            d[n].accept(&out);
            let t = Instant::now();
            for (k, x) in d.iter_mut().enumerate() {
                if k != n {
                    x.apply(&out).unwrap();
                }
            }
            if n == 0 || n + 1 == count {
                println!("yenileme {made:?}, uygulama {:?}, commit {} B", t.elapsed() / (count as u32 - 1), out.commit.len());
            }
        }
        for n in 0..20 {
            let wire = d[2].seal(&format!("s{n}"), "x").unwrap();
            let from = d[2].user.clone();
            d[1].open(&from, &format!("s{n}"), &wire).unwrap();
        }
        println!("diskteki durum {} B", d[1].disk.values().map(|v| v.len()).sum::<usize>());
    }
}

/// Bütün istemcilerin okuması gereken, dosyada duran örnekler: bir cihazın saklanmış durumu ve
/// ona sırayla gelen zarflarla commit.
const VECTOR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/vektorler/grup-1.json");

#[test]
fn kayitli_grup_ornekleri_acilir() {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(VECTOR).unwrap()).unwrap();
    let text = |v: &serde_json::Value| v.as_str().unwrap().to_owned();
    let machine = CryptoMachine::restore(text(&v["cihaz"]), KEY.to_vec()).unwrap();
    let parts = v["grup"].as_object().unwrap().iter();
    let parts = parts.map(|(name, value)| StatePart { name: name.clone(), value: Some(text(value)) }).collect();
    let groups = GroupMachine::restore(machine, parts, KEY.to_vec()).unwrap();
    assert!(groups.is_encrypted(GRUP.into()));
    for step in v["adimlar"].as_array().unwrap() {
        if let Some(epoch) = step["donem"].as_u64() {
            let change = groups.apply_commit(GRUP.into(), 1, epoch, text(&step["commit"])).unwrap().unwrap();
            assert_eq!(change.removed.len(), 1);
            continue;
        }
        let wire = text(&step["zarf"]);
        assert!(wire.starts_with("mimir-e2ee:g1:1:"));
        let opened = groups.open(user(0), GRUP.into(), text(&step["id"]), wire).unwrap();
        assert_eq!((format!("{:?}", opened.kind), opened.body), (text(&step["tur"]), text(&step["metin"])));
    }
}

#[test]
fn sifreli_grubun_aramasina_yalnizca_uyeler_baglanir() {
    let d = group(2);
    let stranger = "99999999-0000-0000-0000-000000000009";
    assert!(d[0].g.may_call(GRUP.to_uppercase(), d[1].user.to_uppercase()));
    assert!(!d[0].g.may_call(GRUP.into(), stranger.into()));
    // Ağacı olmayan düz sohbette karar verilecek dayanak yoktur; şifreli ama anahtarsız grupta kapalıdır.
    let other = "77777777-0000-0000-0000-000000000007";
    assert!(d[0].g.may_call(other.into(), stranger.into()));
    d[0].g.pin_encrypted(other.into());
    assert!(!d[0].g.may_call(other.into(), d[1].user.clone()));
}

/// Örnekleri yeniden üretir. Tel biçimi bilerek değişmedikçe çalıştırılmaz: eskisi açılmaya devam etmelidir.
#[test]
#[ignore = "örnek dosyasını yeniden yazar"]
fn grup_ornegi_yaz() {
    let mut devs = group(3);
    let state = devs[1].m.export_state(KEY.to_vec()).unwrap();
    let disk = devs[1].disk.clone();
    let note = mimir_crypto::PhotoNote {
        id: "aaaaaaaa-0000-0000-0000-00000000000f".into(),
        key: vec![3; 32],
        digest: vec![4; 32],
        size: 1000,
        width: 640,
        height: 480,
    };
    let photo = mimir_crypto::photo_body(note.clone()).unwrap();
    assert_eq!(mimir_crypto::body_kind(photo.clone()), mimir_crypto::BodyKind::Photo { note });
    let mut steps = Vec::new();
    for (n, kind, body) in [
        (1, ItemKind::Message, "merhaba 👋 ğüşıöç"),
        (1, ItemKind::Edit, "düzeltildi"),
        (2, ItemKind::Message, photo.as_str()),
    ] {
        let id = format!("eeeeeeee-0000-0000-0000-{n:012}");
        let wire = devs[0].g.seal(Item { kind, ..item(&id, body) }).unwrap();
        steps.push(serde_json::json!({ "id": id, "tur": format!("{kind:?}"), "zarf": wire, "metin": body }));
    }
    let gone = devs[2].id();
    let out = devs[0].change(vec![], vec![gone], &[]);
    steps.push(serde_json::json!({ "donem": out.epoch, "commit": out.commit }));
    devs[0].accept(&out);
    let id = "eeeeeeee-0000-0000-0000-000000000003";
    let wire = devs[0].seal(id, "sonraki dönem").unwrap();
    steps.push(serde_json::json!({ "id": id, "tur": "Message", "zarf": wire, "metin": "sonraki dönem" }));
    let all = serde_json::json!({ "cihaz": state, "grup": disk, "adimlar": steps });
    std::fs::create_dir_all(std::path::Path::new(VECTOR).parent().unwrap()).unwrap();
    std::fs::write(VECTOR, serde_json::to_string_pretty(&all).unwrap() + "\n").unwrap();
}
