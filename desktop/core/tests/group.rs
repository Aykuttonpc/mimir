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
    let (deniz, _) = device("deniz");
    let (ece, ece_store) = device("ece");
    let (firat, _) = device("firat");
    let gul_id = deniz.friends().unwrap().into_iter().find(|f| f.username == "gul").unwrap().user_id;
    let chat = deniz.create_group("Dörtlü", &[id(&ece), id(&firat), gul_id.clone()], false).unwrap();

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
    let head = head.replacen("\r\n", "\r\nConnection: close\r\n", 1);
    server.write_all(head.as_bytes()).ok()?;
    server.write_all(&body).ok()?;
    let mut reply = Vec::new();
    server.read_to_end(&mut reply).ok()?;
    let commit = head.starts_with("POST") && head.lines().next()?.contains("/commits ");
    let lost = commit && losses.load(Ordering::SeqCst) > 0;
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
    let (irem, _) = device("irem");
    let chat = hakan.create_group("Kayıplı", &[id(&irem)], false).unwrap();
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
    let (jale_device, _) = device("jale");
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
    let people: Vec<_> = names.iter().map(|n| Arc::new(device(n).0)).collect();
    let (guest, _) = device("oya");
    let ids: Vec<_> = people[1..].iter().map(|c| id(c)).collect();
    let chat = people[0].create_group("Kalabalık", &ids, false).unwrap();
    people[0].encrypt_group(&chat).unwrap();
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
    for client in [&oya, &nur] {
        for old in client.security(&id(client)).unwrap().devices.iter().filter(|d| !d.this_device) {
            client.remove_own_device(&old.device_id).unwrap();
        }
    }
    let chat = oya.create_group("Kısa", &[id(&nur)], false).unwrap();
    oya.encrypt_group(&chat).unwrap();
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
