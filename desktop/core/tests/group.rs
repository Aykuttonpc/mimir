//! Şifreli grupların gerçek sunucuya karşı sınamaları. `desktop/e2e.sh` çalıştırır.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mimir_client::{Client, DeviceView, Error, Store};
use serde_json::{json, Value};

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} yok; desktop/e2e.sh ile çalıştır"))
}

fn device_at(url: &str, username: &str) -> (Client, Arc<Store>) {
    let store = Arc::new(Store::in_memory([7; 32]).unwrap());
    let client = Client::new(url, store.clone()).unwrap();
    // Giriş uçları dakikada on denemeyle sınırlı.
    for _ in 0..8 {
        match client.login(username, &env("MIMIR_TEST_PASSWORD")) {
            Err(Error::Refused(429, _)) => std::thread::sleep(Duration::from_secs(10)),
            other => {
                other.unwrap();
                return (client, store);
            }
        }
    }
    panic!("{username} giriş yapamadı");
}

fn device(username: &str) -> (Client, Arc<Store>) {
    device_at(&env("MIMIR_TEST_URL"), username)
}

/// Önceki sınamalardan kalan sessiz cihazlar onay bekler ve yazmayı durdururdu; tek cihazla başlanır.
fn sole_device(username: &str) -> (Client, Arc<Store>) {
    let (client, store) = device(username);
    remove_others(&client);
    (client, store)
}

fn remove_others(client: &Client) {
    for old in client.security(&id(client)).unwrap().devices.iter().filter(|d| !d.this_device) {
        client.remove_own_device(&old.device_id).unwrap();
    }
}

fn id(client: &Client) -> String {
    client.me().unwrap().id
}

/// Kişilerin yazdıkları; üyelik bildirimleri ayrı.
fn bodies(client: &Client, chat: &str) -> Vec<String> {
    let all = client.messages(chat, None).unwrap().into_iter();
    all.filter(|m| m.status != "notice").map(|m| if m.status == "unreadable" { "?".into() } else { m.body }).collect()
}

fn notices(client: &Client, chat: &str) -> String {
    let all = client.messages(chat, None).unwrap().into_iter();
    all.filter(|m| m.status == "notice").map(|m| m.body).collect::<Vec<_>>().join("\n")
}

fn this_device(client: &Client) -> DeviceView {
    client.security(&id(client)).unwrap().devices.into_iter().find(|d| d.this_device).unwrap()
}

fn raw(client: &Client, method: &str, path: &str, body: Value) -> (u16, Value) {
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
    let request = ureq::http::Request::builder()
        .method(method)
        .uri(format!("{}{path}", env("MIMIR_TEST_URL")))
        .header("Authorization", format!("Bearer {}", client.access_token().unwrap()))
        .header("X-App-Version", "9.9.9")
        .header("X-Device-Id", this_device(client).device_id)
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .unwrap();
    let mut response = agent.run(request).unwrap();
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().unwrap();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// Şifrelemeden habersiz eski istemcinin yaptığı gibi düz grup kurar.
fn plain_group(client: &Client, name: &str, members: &[String]) -> String {
    let body = json!({ "type": "Group", "name": name, "memberIds": members });
    let (status, reply) = raw(client, "POST", "api/conversations", body);
    assert!(matches!(status, 200 | 201), "{status}: {reply}");
    client.refresh_conversations().unwrap();
    reply["id"].as_str().unwrap().to_owned()
}

fn friend(client: &Client, name: &str) -> String {
    client.friends().unwrap().into_iter().find(|f| f.username == name).unwrap().user_id
}

fn refused(reply: (u16, Value), status: u16, code: &str) {
    assert_eq!((reply.0, reply.1["error"].as_str().unwrap_or("")), (status, code), "{}", reply.1);
}

fn everyone_reads(people: &[&Client], chat: &str, last: &[&str]) {
    for client in people {
        client.sync().unwrap();
        let seen = bodies(client, chat);
        assert!(seen.ends_with(&last.iter().map(|s| s.to_string()).collect::<Vec<_>>()), "{}: {seen:?}", id(client));
    }
}

/// Tek akış: adımlar birbirinin bıraktığı durumu kullanır.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn grup_sifrelenir_uyeler_degisir() {
    let (deniz, _) = sole_device("deniz");
    let (ece, ece_store) = device("ece");
    let (firat, _) = device("firat");
    let gul_id = deniz.friends().unwrap().into_iter().find(|f| f.username == "gul").unwrap().user_id;
    let chat = plain_group(&deniz, "Dörtlü", &[id(&ece), id(&firat), gul_id.clone()]);

    // gul hiç giriş yapmadı: grup çevrilemez, bugünkü gibi düz metinle çalışır.
    let view = deniz.group_security(&chat).unwrap();
    assert!(!view.encrypted && !view.can_encrypt && view.blockers.iter().any(|b| b.username == "gul"));
    assert!(view.text.starts_with("Uçtan uca şifreli değil"), "{}", view.text);
    assert!(matches!(deniz.encrypt_group(&chat), Err(Error::GroupNotReady(names)) if names == "gul"));
    ece.sync().unwrap();
    ece.refresh_conversations().unwrap();
    ece.send(&chat, "düz").unwrap();
    refused(raw(&ece, "POST", &format!("api/messages/{chat}"), json!({ "content": "mimir-e2ee:g1:1:1:AAAA" })), 400, "group_not_encrypted");

    // Üye olmayan yönetici olsa da çeviremez; sıradan üye de.
    let (gul, _) = device("gul");
    assert!(matches!(ece.encrypt_group(&chat), Err(Error::Refused(403, _))));
    assert!(deniz.group_security(&chat).unwrap().can_encrypt);
    deniz.encrypt_group(&chat).unwrap();
    deniz.send(&chat, "bir").unwrap();
    everyone_reads(&[&deniz, &ece, &firat, &gul], &chat, &["düz", "bir"]);
    assert!(notices(&ece, &chat).contains("Önceki mesajlar şifresiz gönderildi"));
    for (n, client) in [&ece, &firat, &gul].into_iter().enumerate() {
        assert!(client.conversations().unwrap().iter().any(|c| c.id == chat && c.encrypted));
        client.send(&chat, &format!("yanıt {n}")).unwrap();
    }
    everyone_reads(&[&deniz, &ece, &firat, &gul], &chat, &["bir", "yanıt 0", "yanıt 1", "yanıt 2"]);
    assert_eq!(deniz.sync().unwrap().received, 0);

    // Sunucu düz metni, eski dönemi ve gruptan habersiz istemcinin üye eklemesini reddeder.
    let path = format!("api/messages/{chat}");
    refused(raw(&ece, "POST", &path, json!({ "content": "düz" })), 400, "encryption_required");
    refused(raw(&ece, "POST", &path, json!({ "content": "mimir-e2ee:g1:x" })), 400, "encryption_required");
    refused(raw(&ece, "POST", &path, json!({ "content": "mimir-e2ee:g1:1:0:AAAA" })), 409, "stale_epoch");
    refused(raw(&deniz, "POST", &format!("api/conversations/{chat}/members"), json!({ "userId": gul_id })), 409, "group_encrypted");
    let commits = format!("api/mls/{chat}/commits");
    let forged = |epoch: u64, extra: Value| {
        let mut body = json!({ "id": uuid::Uuid::new_v4().to_string(), "generation": 1, "epoch": epoch, "content": "AAAA",
            "added": [], "removed": [], "addedUsers": [], "removedUsers": [] });
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        body
    };
    refused(raw(&ece, "POST", &commits, forged(0, json!({}))), 409, "stale_epoch");
    refused(raw(&ece, "POST", &commits, forged(7, json!({}))), 409, "stale_epoch");
    assert_eq!(raw(&ece, "POST", &commits, forged(1, json!({ "removedUsers": [gul_id] }))).0, 403);
    assert_eq!(raw(&ece, "POST", &commits, forged(1, json!({ "removed": [this_device(&gul).curve25519] }))).0, 403);
    refused(raw(&deniz, "POST", &commits, forged(1, json!({ "removedUsers": [gul_id] }))), 400, "device_left_behind");

    // Düzenleme ve silme
    let message = ece.send(&chat, "yanlsı").unwrap();
    ece.edit(&message, "yanlış").unwrap();
    everyone_reads(&[&deniz, &gul], &chat, &["yanlış"]);
    ece.delete(&message).unwrap();
    everyone_reads(&[&deniz, &gul], &chat, &["yanıt 2"]);

    // Çıkarılan üye yeni mesajı okuyamaz ve yazamaz.
    assert!(matches!(ece.remove_member(&chat, &gul_id), Err(Error::Refused(403, _))));
    deniz.sync().unwrap();
    deniz.remove_member(&chat, &gul_id).unwrap();
    deniz.send(&chat, "gul yok").unwrap();
    gul.sync().unwrap();
    assert!(!bodies(&gul, &chat).contains(&"gul yok".into()));
    assert!(gul.send(&chat, "ben buradayım").is_err());
    assert_eq!(raw(&gul, "GET", &format!("api/mls/{chat}"), json!({})).0, 403);
    assert_eq!(raw(&gul, "GET", &format!("{commits}?generation=1&after=0"), json!({})).0, 403);
    everyone_reads(&[&ece, &firat], &chat, &["gul yok"]);
    assert!(notices(&ece, &chat).contains("Artık grupta olmayan: gul"), "{}", notices(&ece, &chat));

    // Geri gelen üye arada yazılanı okuyamaz.
    deniz.add_members(&chat, std::slice::from_ref(&gul_id)).unwrap();
    deniz.send(&chat, "gul geldi").unwrap();
    everyone_reads(&[&ece, &firat, &gul], &chat, &["gul geldi"]);
    assert!(!bodies(&gul, &chat).iter().any(|b| b == "gul yok" || b == "?"));
    assert!(notices(&firat, &chat).contains("Gruba katılan: gul. Ekleyen: deniz"));

    // Yeni cihaz ancak sahibi onaylayınca girer; onaylanınca herkes görür.
    let (tablet, _) = device("ece");
    deniz.send(&chat, "tablet yok").unwrap();
    tablet.sync().unwrap();
    assert!(!bodies(&tablet, &chat).contains(&"tablet yok".into()));
    let new = this_device(&tablet);
    ece.sync().unwrap();
    ece.security(&id(&ece)).unwrap();
    ece.approve_own_device(&new.device_id, &new.curve25519).unwrap();
    let old = this_device(&ece);
    tablet.security(&id(&ece)).unwrap();
    tablet.approve_own_device(&old.device_id, &old.curve25519).unwrap();
    deniz.sync().unwrap();
    deniz.send(&chat, "tablet var").unwrap();
    everyone_reads(&[&ece, &firat, &gul, &tablet], &chat, &["tablet var"]);
    assert!(notices(&firat, &chat).contains("Yeni cihazı eklenen: ece"), "{}", notices(&firat, &chat));
    tablet.send(&chat, "tabletten").unwrap();
    everyone_reads(&[&deniz, &ece, &firat, &gul], &chat, &["tabletten"]);

    // Kaldırılan cihazın anahtarı bir sonraki mesajdan önce geçersiz olur.
    ece.remove_own_device(&new.device_id).unwrap();
    firat.sync().unwrap();
    firat.send(&chat, "tablet kalktı").unwrap();
    everyone_reads(&[&deniz, &ece, &gul], &chat, &["tablet kalktı"]);
    let view = firat.group_security(&chat).unwrap();
    assert_eq!(view.members.iter().map(|m| m.devices).sum::<u32>(), 4);

    // Kendi ayrılan üye: kalanlar anahtarı yeniler.
    gul.leave_group(&chat).unwrap();
    firat.sync().unwrap();
    firat.send(&chat, "üç kişiyiz").unwrap();
    everyone_reads(&[&deniz, &ece], &chat, &["üç kişiyiz"]);
    assert!(!firat.group_security(&chat).unwrap().members.iter().any(|m| m.username == "gul"));

    // Uygulama yeniden açılır: durum diskten sürer, çok geride kalan cihaz yetişir.
    drop(ece);
    for n in 0..3 {
        deniz.add_members(&chat, std::slice::from_ref(&gul_id)).unwrap();
        deniz.remove_member(&chat, &gul_id).unwrap();
        deniz.send(&chat, &format!("tur {n}")).unwrap();
    }
    let ece = Client::new(&env("MIMIR_TEST_URL"), ece_store).unwrap();
    ece.start().unwrap();
    everyone_reads(&[&ece, &firat], &chat, &["üç kişiyiz", "tur 0", "tur 1", "tur 2"]);

    // Yönetici anahtarı baştan kurar.
    assert!(ece.reset_group(&chat).is_err());
    deniz.reset_group(&chat).unwrap();
    deniz.send(&chat, "yeni kuşak").unwrap();
    everyone_reads(&[&ece, &firat], &chat, &["yeni kuşak"]);
    ece.send(&chat, "tamam").unwrap();
    everyone_reads(&[&deniz, &firat], &chat, &["tamam"]);
    assert!(notices(&ece, &chat).contains("baştan kuruldu"));
}

fn try_login(name: &str, store: &Arc<Store>) -> (Client, Result<(), Error>) {
    let client = Client::new(&env("MIMIR_TEST_URL"), store.clone()).unwrap();
    loop {
        match client.login(name, &env("MIMIR_TEST_PASSWORD")) {
            Err(Error::Refused(429, _)) => std::thread::sleep(Duration::from_secs(10)),
            other => return (client, other.map(|_| ())),
        }
    }
}

/// Kaldırılan cihaz ne eldeki oturumuyla ne aynı anahtarla döner; grubun yeni anahtarını da alamaz.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn kaldirilan_cihaz_geri_donemez() {
    let (defne, _) = device("defne");
    let (emre, _) = device("emre");
    let (lost, lost_store) = device("defne");
    let new = this_device(&lost);
    defne.security(&id(&defne)).unwrap();
    defne.approve_own_device(&new.device_id, &new.curve25519).unwrap();
    let old = this_device(&defne);
    lost.security(&id(&lost)).unwrap();
    lost.approve_own_device(&old.device_id, &old.curve25519).unwrap();
    let chat = defne.create_group("Kayıp telefon", &[id(&emre)], false).unwrap();
    let direct = defne.open_direct(&id(&emre)).unwrap();
    defne.send(&chat, "üç cihazdayız").unwrap();
    everyone_reads(&[&emre, &lost], &chat, &["üç cihazdayız"]);
    let held = lost.access_token().unwrap();

    defne.remove_own_device(&new.device_id).unwrap();
    emre.sync().unwrap();
    let devices: u32 = emre.group_security(&chat).unwrap().members.iter().map(|m| m.devices).sum();
    assert_eq!(devices, 2, "kaldırılan cihaz grupta kaldı");
    emre.send(&chat, "telefon gitti").unwrap();
    emre.send(&direct, "burada da").unwrap();
    everyone_reads(&[&defne], &chat, &["telefon gitti"]);

    assert!(matches!(lost.sync(), Err(Error::DeviceRemoved)));
    assert!(lost.access_token().is_err() && lost.device_removed().unwrap());
    let status = ureq::get(&format!("{}api/messages/pending", env("MIMIR_TEST_URL")))
        .header("Authorization", &format!("Bearer {held}")).header("X-App-Version", "9.9.9").call();
    assert!(matches!(status, Err(ureq::Error::StatusCode(401))), "eldeki belirteç geçti");
    // Yerel geçmiş durur; açılışta da durum bilinir.
    assert_eq!(bodies(&lost, &chat).last().unwrap(), "üç cihazdayız");
    drop(lost);
    let (lost, again) = try_login("defne", &lost_store);
    assert!(matches!(again, Err(Error::DeviceRemoved)), "{again:?}");
    assert!(lost.device_removed().unwrap());

    // Kullanıcı silmeyi seçince yeni anahtarla, onay bekleyen yeni bir cihaz olarak girer.
    lost.logout().unwrap();
    let (back, again) = try_login("defne", &lost_store);
    again.unwrap();
    assert!(!back.device_removed().unwrap() && bodies(&back, &chat).is_empty());
    assert_ne!(this_device(&back).curve25519, new.curve25519);
    defne.security(&id(&defne)).unwrap();
    assert!(defne.own_devices_waiting().unwrap(), "geri dönen cihaz onaysız güvenildi");
    emre.send(&chat, "hâlâ yok").unwrap();
    back.sync().unwrap();
    assert!(!bodies(&back, &chat).contains(&"hâlâ yok".into()));
}

/// Araya girip istenen commit yanıtlarını yutar: sunucu işler, istemci öğrenemez.
fn lossy() -> (String, Arc<AtomicUsize>) {
    let target = env("MIMIR_TEST_URL").trim_start_matches("http://").trim_end_matches('/').to_owned();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let losses = Arc::new(AtomicUsize::new(0));
    let left = losses.clone();
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let (left, target) = (left.clone(), target.clone());
            std::thread::spawn(move || relay(client, &target, &left));
        }
    });
    (url, losses)
}

/// `lossy` bağlantısında grup şifrelemesini tanımayan eski uygulama gibi davranır.
const OLD_APP: usize = usize::MAX;

fn relay(mut client: TcpStream, target: &str, losses: &AtomicUsize) -> Option<()> {
    let mut server = TcpStream::connect(target).ok()?;
    let mut request = Vec::new();
    let mut byte = [0];
    while !request.ends_with(b"\r\n\r\n") {
        client.read_exact(&mut byte).ok()?;
        request.push(byte[0]);
    }
    let head = String::from_utf8(request).ok()?;
    let length = head
        .lines()
        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse().ok()))
        .unwrap_or(0);
    let mut body = vec![0; length];
    client.read_exact(&mut body).ok()?;
    if losses.load(Ordering::SeqCst) == OLD_APP && head.lines().next()?.contains("/api/mls/") {
        return client.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").ok();
    }
    let head = head.replacen("\r\n", "\r\nConnection: close\r\n", 1);
    server.write_all(head.as_bytes()).ok()?;
    server.write_all(&body).ok()?;
    let mut reply = Vec::new();
    server.read_to_end(&mut reply).ok()?;
    let line = head.lines().next()?;
    let counted = head.starts_with("POST") && (line.contains("/commits ") || line.contains("/encrypted "));
    let lost = counted && losses.load(Ordering::SeqCst) > 0;
    if lost {
        losses.fetch_sub(1, Ordering::SeqCst);
    } else {
        client.write_all(&reply).ok()?;
    }
    Some(())
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn yanit_kaybolsa_da_grup_surer() {
    let (url, losses) = lossy();
    let (hakan, store) = device_at(&url, "hakan");
    remove_others(&hakan);
    let (irem, _) = sole_device("irem");
    let chat = plain_group(&hakan, "Kayıplı", &[id(&irem)]);
    irem.refresh_conversations().unwrap();
    irem.send(&chat, "çevrilmeden önce").unwrap();

    // Kuruluş işlendi ama yanıt gelmedi; uygulama kapanıp açılıyor.
    losses.store(1, Ordering::SeqCst);
    assert!(matches!(hakan.encrypt_group(&chat), Err(Error::Network)));
    assert_eq!(losses.load(Ordering::SeqCst), 0, "yanıt yutulmadı");
    irem.sync().unwrap();
    irem.send(&chat, "ilk şifreli").unwrap();
    drop(hakan);
    let hakan = Client::new(&url, store.clone()).unwrap();
    hakan.sync().unwrap();
    assert_eq!(bodies(&hakan, &chat), ["çevrilmeden önce", "ilk şifreli"]);

    // Üyelik commit'inde de aynısı.
    let jale = irem.friends().unwrap().into_iter().find(|f| f.username == "jale").unwrap().user_id;
    let (jale_device, _) = sole_device("jale");
    losses.store(1, Ordering::SeqCst);
    assert!(matches!(hakan.add_members(&chat, std::slice::from_ref(&jale)), Err(Error::Network)));
    jale_device.sync().unwrap();
    jale_device.refresh_conversations().unwrap();
    jale_device.send(&chat, "buradayım").unwrap();
    drop(hakan);
    let hakan = Client::new(&url, store).unwrap();
    hakan.sync().unwrap();
    hakan.send(&chat, "gördüm").unwrap();
    everyone_reads(&[&irem, &jale_device], &chat, &["gördüm"]);
    everyone_reads(&[&hakan, &irem], &chat, &["buradayım", "gördüm"]);
    assert_eq!(notices(&hakan, &chat).matches("Gruba katılan: jale").count(), 1);
}

/// Herkes aynı anda yazarken üyelik de değişir; kimse mesaj kaybetmez, kimse aynı mesajı iki kez görmez.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn es_zamanli_yazma_ve_uyelik() {
    let names = ["kaan", "lale", "mert", "nur"];
    let people: Vec<_> = names.iter().map(|n| Arc::new(sole_device(n).0)).collect();
    let (guest, _) = sole_device("oya");
    let ids: Vec<_> = people[1..].iter().map(|c| id(c)).collect();
    let chat = people[0].create_group("Kalabalık", &ids, false).unwrap();
    for client in &people {
        client.sync().unwrap();
        client.refresh_conversations().unwrap();
    }
    let failures = Arc::new(Mutex::new(Vec::new()));
    let threads: Vec<_> = people
        .iter()
        .cloned()
        .enumerate()
        .map(|(n, client)| {
            let (chat, failures, guest) = (chat.clone(), failures.clone(), id(&guest));
            std::thread::spawn(move || {
                for k in 0..8 {
                    if let Err(e) = client.send(&chat, &format!("{n}-{k}")) {
                        failures.lock().unwrap().push(format!("{n}-{k}: {e:?}"));
                    }
                    if n == 0 && k % 2 == 0 {
                        client.add_members(&chat, std::slice::from_ref(&guest)).unwrap();
                        client.remove_member(&chat, &guest).unwrap();
                    }
                    client.sync().unwrap();
                }
            })
        })
        .collect();
    threads.into_iter().for_each(|t| t.join().unwrap());
    assert!(failures.lock().unwrap().is_empty(), "{:?}", failures.lock().unwrap());
    for client in &people {
        client.sync().unwrap();
        let mut seen = bodies(client, &chat);
        seen.sort();
        let all: Vec<_> = (0..4).flat_map(|n| (0..8).map(move |k| format!("{n}-{k}"))).collect();
        assert_eq!(seen, all);
    }
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn paket_bir_kez_verilir_ve_islenen_commit_silinir() {
    let (oya, _) = device("oya");
    let (nur, _) = device("nur");
    let curve = this_device(&nur).curve25519;
    let claim = || {
        let (status, found) = raw(&oya, "POST", "api/mls/key-packages/claim", json!({ "devices": [curve] }));
        assert_eq!((status, found.as_array().unwrap().len()), (200, 1));
        found[0].clone()
    };
    let (first, second) = (claim(), claim());
    assert!(first["lastResort"] == false && second["lastResort"] == false && first["content"] != second["content"]);
    // Tanımadığı kişinin anahtarı verilmez: yönetici kimsenin arkadaşı değil.
    let (admin, _) = device("yonetici");
    let (_, found) = raw(&admin, "POST", "api/mls/key-packages/claim", json!({ "devices": [curve] }));
    assert_eq!(found, json!([]));

    // Yeni kurulan kısa ömürlü gruptaki bütün cihazlar geçince commit'ler durmaz. Aynı hesapların
    // önceki sınamalardan kalan sessiz cihazları önce kaldırılır.
    remove_others(&oya);
    remove_others(&nur);
    let chat = oya.create_group("Kısa", &[id(&nur)], false).unwrap();
    let kept = |after: u64| {
        let (status, list) = raw(&oya, "GET", &format!("api/mls/{chat}/commits?generation=1&after={after}"), json!({}));
        assert_eq!(status, 200);
        list.as_array().unwrap().len()
    };
    nur.sync().unwrap();
    let guest = oya.friends().unwrap().into_iter().find(|f| f.username == "mert").unwrap().user_id;
    let mert = device("mert");
    oya.add_members(&chat, std::slice::from_ref(&guest)).unwrap();
    assert_eq!(kept(1), 1, "nur henüz geçmedi");
    oya.remove_member(&chat, &guest).unwrap();
    nur.sync().unwrap();
    assert_eq!(kept(0), 0);
    drop(mert);
}

/// Grup baştan şifrelidir: hazır olmayan üye kurulumu durdurmaz, güncelleyince kendiliğinden girer.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn yeni_grup_bastan_sifreli() {
    let (kaan, _) = sole_device("kaan");
    let (lale, _) = sole_device("lale");
    let tarik = friend(&kaan, "tarik");
    let umut = friend(&kaan, "umut");
    let chat = kaan.create_group("Baştan", &[id(&lale), tarik.clone(), umut.clone()], true).unwrap();

    let view = kaan.group_security(&chat).unwrap();
    assert!(view.encrypted && view.joined && !view.can_encrypt);
    assert_eq!(view.text, "Mesajlar uçtan uca şifreli. Güncelleyince katılacak: tarik, umut.");
    assert_eq!(view.members.iter().filter(|m| m.waiting).count(), 2);
    assert!(kaan.conversations().unwrap().iter().any(|c| c.id == chat && c.encrypted && c.pomodoro));

    // İlk mesaj sunucuda okunamaz, düz mesaj hiç kabul edilmez.
    kaan.send(&chat, "ilk mesaj").unwrap();
    let (_, waiting) = raw(&lale, "GET", "api/messages/pending?limit=200", json!({}));
    let row = waiting.as_array().unwrap().iter().find(|r| r["conversationId"] == chat.as_str()).unwrap();
    assert!(row["content"].as_str().unwrap().starts_with("mimir-e2ee:g1:") && !waiting.to_string().contains("ilk mesaj"));
    let path = format!("api/messages/{chat}");
    refused(raw(&kaan, "POST", &path, json!({ "content": "düz" })), 400, "encryption_required");
    everyone_reads(&[&lale], &chat, &["ilk mesaj"]);
    assert!(!notices(&lale, &chat).contains("şifresiz"), "{}", notices(&lale, &chat));
    assert!(lale.group_security(&chat).unwrap().text.contains("tarik, umut"), "listeyi davetle giren de bilir");

    // Güncelleyen üyeyi yöneticinin istemcisi mesaj beklemeden ekler; öncekini okuyamaz.
    let (tarik_device, _) = sole_device("tarik");
    kaan.sync().unwrap();
    tarik_device.sync().unwrap();
    assert!(tarik_device.group_security(&chat).unwrap().joined);
    kaan.send(&chat, "tarik geldi").unwrap();
    everyone_reads(&[&lale, &tarik_device], &chat, &["tarik geldi"]);
    assert_eq!(bodies(&tarik_device, &chat), ["tarik geldi"]);
    assert!(notices(&lale, &chat).contains("tarik"), "{}", notices(&lale, &chat));

    // Yönetici çevrimdışıyken sıradan üyenin mesajı da bekleyeni içeri alır.
    let (umut_device, _) = sole_device("umut");
    lale.sync().unwrap();
    assert!(!lale.group_security(&chat).unwrap().members.iter().any(|m| m.user_id == umut && m.devices > 0));
    lale.send(&chat, "umut da geldi").unwrap();
    everyone_reads(&[&kaan, &tarik_device, &umut_device], &chat, &["umut da geldi"]);
    umut_device.send(&chat, "hepimiz").unwrap();
    everyone_reads(&[&kaan, &lale, &tarik_device], &chat, &["hepimiz"]);
    assert_eq!(kaan.group_security(&chat).unwrap().text, "Mesajlar uçtan uca şifreli.");
}

/// Üyenin sonradan güncellenen ikinci cihazı da, anahtarı düşen cihaz da kimse yazmadan eklenir.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn bekleyen_cihaz_mesajsiz_eklenir() {
    let (url, app) = lossy();
    app.store(OLD_APP, Ordering::SeqCst);
    let (old, old_store) = device_at(&url, "hakan");
    let (phone, _) = device("hakan");
    for (mine, other) in [(&old, &phone), (&phone, &old)] {
        let other = this_device(other);
        mine.security(&id(mine)).unwrap();
        mine.approve_own_device(&other.device_id, &other.curve25519).unwrap();
    }
    let (rana, _) = sole_device("rana");
    let first = rana.create_group("Beklemez", &[id(&phone)], false).unwrap();
    let second = rana.create_group("Beklemez iki", &[id(&phone)], false).unwrap();
    phone.sync().unwrap();
    let joined = |client: &Client, chat: &str| client.group_security(chat).unwrap().joined;
    assert!(joined(&phone, &first) && joined(&phone, &second));

    // Eski uygulama güncellenip yeniden açıldı: iki grupta da yöneticinin istemcisi ekler.
    app.store(0, Ordering::SeqCst);
    drop(old);
    let old = Client::new(&url, old_store).unwrap();
    old.start().unwrap();
    old.sync().unwrap();
    assert!(!joined(&old, &first) && !joined(&old, &second));
    rana.sync().unwrap();
    old.sync().unwrap();
    assert!(joined(&old, &first) && joined(&old, &second));

    // Yönetici çevrimdışıyken sahibinin öbür cihazı yeter.
    assert_eq!(raw(&old, "POST", &format!("api/mls/{first}/rejoin"), json!({})).0, 204);
    old.sync().unwrap();
    assert!(!joined(&old, &first));
    phone.sync().unwrap();
    old.sync().unwrap();
    assert!(joined(&old, &first));
    old.send(&first, "bilgisayardan").unwrap();
    everyone_reads(&[&rana, &phone], &first, &["bilgisayardan"]);
}

/// Bekleyen üye çıkarılınca ya da kendisi ayrılınca, sonradan güncellese de içeri alınmaz.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn bekleyen_uye_cikarilir() {
    let (mert, _) = device("mert");
    let (nur, _) = device("nur");
    let (vedat, yeliz) = (friend(&mert, "vedat"), friend(&mert, "yeliz"));
    let chat = mert.create_group("Bekleyen", &[id(&nur), vedat.clone(), yeliz.clone()], false).unwrap();
    nur.sync().unwrap();
    mert.remove_member(&chat, &vedat).unwrap();
    nur.sync().unwrap();
    assert!(notices(&nur, &chat).contains("Artık grupta olmayan: vedat"), "{}", notices(&nur, &chat));

    // Eski istemci anahtar paketi yüklemeden ayrılır; kalan sıradan üye yazmayı sürdürür.
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
    let url = env("MIMIR_TEST_URL");
    let login = json!({ "usernameOrEmail": "yeliz", "password": env("MIMIR_TEST_PASSWORD") });
    let mut reply = Value::Null;
    for _ in 0..8 {
        let mut response = agent.post(format!("{url}api/auth/login")).send_json(&login).unwrap();
        if response.status().as_u16() == 200 {
            reply = response.body_mut().read_json().unwrap();
            break;
        }
        std::thread::sleep(Duration::from_secs(10));
    }
    let token = reply["accessToken"].as_str().expect("giriş");
    let left = agent
        .delete(format!("{url}api/conversations/{chat}/members/{yeliz}"))
        .header("Authorization", format!("Bearer {token}"))
        .header("X-App-Version", "9.9.9")
        .call()
        .unwrap();
    assert!(left.status().is_success(), "{}", left.status());
    nur.sync().unwrap();
    nur.send(&chat, "iki kişiyiz").unwrap();
    everyone_reads(&[&mert], &chat, &["iki kişiyiz"]);
    assert_eq!(mert.group_security(&chat).unwrap().text, "Mesajlar uçtan uca şifreli.");
    let (late, _) = device("vedat");
    mert.sync().unwrap();
    mert.send(&chat, "vedat yok").unwrap();
    late.sync().unwrap();
    assert!(bodies(&late, &chat).is_empty());
}

/// Kurulum hangi adımda kesilirse kesilsin grup düz çalışmaz, yeniden açılınca tamamlanır.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn yarida_kalan_kurulum_tamamlanir() {
    let (url, losses) = lossy();
    let (hale, store) = device_at(&url, "hale");
    let (jale, _) = device("jale");
    let path = |chat: &str| format!("api/messages/{chat}");
    let ours = |client: &Client, name: &str| {
        let all = client.conversations().unwrap().into_iter();
        all.filter(|c| c.title == name).map(|c| c.id).collect::<Vec<_>>()
    };

    // Grup açıldı, yanıt gelmedi; uygulama kapandı.
    losses.store(1, Ordering::SeqCst);
    assert!(matches!(hale.create_group("Yarım", &[id(&jale)], false), Err(Error::Network)));
    drop(hale);
    jale.refresh_conversations().unwrap();
    let chat = ours(&jale, "Yarım").remove(0);
    refused(raw(&jale, "POST", &path(&chat), json!({ "content": "düz" })), 400, "encryption_required");
    assert!(jale.send(&chat, "erken").is_err());
    assert!(jale.group_security(&chat).unwrap().text.starts_with("Grubun şifrelemesi kuruluyor"));
    let hale = Client::new(&url, store.clone()).unwrap();
    hale.sync().unwrap();
    hale.refresh_conversations().unwrap();
    assert_eq!(ours(&hale, "Yarım"), [chat.clone()]);
    hale.send(&chat, "tamamlandı").unwrap();
    everyone_reads(&[&jale], &chat, &["tamamlandı"]);

    // Yanıt kaybolunca yeniden denenen istek ikinci grup açmaz.
    losses.store(1, Ordering::SeqCst);
    assert!(hale.create_group("Tek", &[id(&jale)], false).is_err());
    let chat = hale.create_group("Tek", &[id(&jale)], false).unwrap();
    jale.refresh_conversations().unwrap();
    assert_eq!(ours(&jale, "Tek"), [chat]);

    // Kuruluş commit'inin yanıtı kayboldu: grup yine açılır, sıradaki eşitleme sürdürür.
    let friend_id = friend(&hale, "ziya");
    let body = json!({ "id": uuid::Uuid::new_v4().to_string(), "name": "x", "memberIds": [friend_id] });
    assert_eq!(raw(&hale, "POST", "api/conversations/encrypted", body.clone()).0, 201);
    assert_eq!(raw(&hale, "POST", "api/conversations/encrypted", body.clone()).0, 200);
    refused(raw(&jale, "POST", "api/conversations/encrypted", body.clone()), 409, "id_in_use");

    // Kuran cihaz kaybolduysa yönetici başka cihazından kurar.
    let lost = body["id"].as_str().unwrap();
    hale.sync().unwrap();
    assert!(!hale.group_security(lost).unwrap().joined);
    hale.reset_group(lost).unwrap();
    hale.send(lost, "kurdum").unwrap();
    assert_eq!(hale.group_security(lost).unwrap().text, "Mesajlar uçtan uca şifreli. Güncelleyince katılacak: ziya.");
}

/// Yayındaki istemci: düz grubu eskisi gibi çalışır, şifreli gruba yazamadığını hatayla öğrenir.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn eski_istemcinin_grubu_duz_kalir() {
    let (gizem, _) = device("gizem");
    let (pelin, _) = device("pelin");
    let chat = plain_group(&gizem, "Eski", &[id(&pelin)]);
    let path = format!("api/messages/{chat}");
    assert_eq!(raw(&gizem, "POST", &path, json!({ "content": "eskiden" })).0, 201);
    pelin.sync().unwrap();
    pelin.refresh_conversations().unwrap();
    pelin.send(&chat, "düz yanıt").unwrap();
    assert_eq!(bodies(&pelin, &chat), ["eskiden", "düz yanıt"]);
    assert!(!pelin.group_security(&chat).unwrap().encrypted, "var olan grup kendiliğinden çevrilmez");
    assert!(gizem.group_security(&chat).unwrap().can_encrypt);

    let (_, before) = raw(&gizem, "GET", "api/conversations", json!({}));
    let sealed = gizem.create_group("Yeni", &[id(&pelin)], false).unwrap();
    let (status, after) = raw(&gizem, "GET", "api/conversations", json!({}));
    assert_eq!((status, after.as_array().unwrap().len()), (200, before.as_array().unwrap().len() + 1));
    refused(raw(&pelin, "POST", &format!("api/messages/{sealed}"), json!({ "content": "x" })), 400, "encryption_required");
}
