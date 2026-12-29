//! Gerçek sunucuya karşı uçtan uca sınamalar. `desktop/e2e.sh` çalıştırır.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use mimir_client::realtime::{listen, Event};
use mimir_client::{Client, Error, Store};
use serde_json::{json, Value};

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} yok; desktop/e2e.sh ile çalıştır"))
}

fn device(username: &str) -> (Client, Arc<Store>) {
    let store = Arc::new(Store::in_memory([7; 32]).unwrap());
    let client = Client::new(&env("MIMIR_TEST_URL"), store.clone()).unwrap();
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

/// Sınamalar arası paylaşılan oturum: giriş uçları dakikada on denemeyle sınırlı.
fn shared(username: &str) -> Arc<Client> {
    static CLIENTS: std::sync::Mutex<Vec<(String, Arc<Client>)>> = std::sync::Mutex::new(Vec::new());
    let mut clients = CLIENTS.lock().unwrap();
    if let Some((_, client)) = clients.iter().find(|(name, _)| name == username) {
        return client.clone();
    }
    let client = Arc::new(device(username).0);
    clients.push((username.to_owned(), client.clone()));
    client
}

fn id(client: &Client) -> String {
    client.me().unwrap().id
}

fn bodies(client: &Client, conversation: &str) -> Vec<String> {
    let all = client.messages(conversation, None).unwrap().into_iter();
    all.filter(|m| m.status != "notice").map(|m| m.body).collect()
}

fn raw(client: &Client, method: &str, path: &str, body: Value) -> (u16, Value) {
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
    let request = ureq::http::Request::builder()
        .method(method)
        .uri(format!("{}{path}", client.base()))
        .header("Authorization", format!("Bearer {}", client.access_token().unwrap()))
        .header("X-App-Version", "9.9.9")
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .unwrap();
    let mut response = agent.run(request).unwrap();
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().unwrap();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// Tek akış: adımlar birbirinin bıraktığı durumu kullanır. Hesaplarda başka cihaz
/// olmamalı; sınamalar ada göre sıralandığı için adı ilk sırada kalmalı.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn birebir_mesajlasma() {
    let (ayse, _) = device("ayse");
    let (burak, burak_store) = device("burak");
    let chat = ayse.open_direct(&id(&burak)).unwrap();

    // Gidip gelen mesaj
    let first = ayse.send(&chat, "merhaba").unwrap();
    assert_eq!(burak.sync().unwrap().received, 1);
    burak.refresh_conversations().unwrap();
    assert_eq!(bodies(&burak, &chat), ["merhaba"]);
    assert_eq!(burak.conversations().unwrap()[0].unread, 1);
    burak.mark_read(&chat).unwrap();
    burak.send(&chat, "selam").unwrap();
    assert_eq!(ayse.sync().unwrap().received, 1);
    assert_eq!(bodies(&ayse, &chat), ["merhaba", "selam"]);
    assert_eq!(burak.sync().unwrap().received, 0, "alındı bildirilen mesaj yeniden gelmemeli");

    // Düzenleme ve silme
    ayse.edit(&first, "merhaba!").unwrap();
    burak.sync().unwrap();
    let seen = burak.messages(&chat, None).unwrap();
    assert!(seen[0].body == "merhaba!" && seen[0].edited);
    let gone = ayse.send(&chat, "yanlış").unwrap();
    burak.sync().unwrap();
    ayse.delete(&gone).unwrap();
    burak.sync().unwrap();
    assert_eq!(bodies(&burak, &chat), ["merhaba!", "selam"]);

    // Açık metin ve başkasının kimliği reddedilir
    let path = format!("api/messages/{chat}");
    let (status, reply) = raw(&ayse, "POST", &path, json!({ "content": "düz metin" }));
    assert_eq!((status, reply["error"].as_str()), (400, Some("encryption_required")));
    let (status, reply) = raw(&ayse, "PATCH", &format!("api/messages/{first}"),
        json!({ "content": "düz metin", "conversationId": chat }));
    assert_eq!((status, reply["error"].as_str()), (400, Some("encryption_required")));

    // Güvenlik kodu iki tarafta aynı
    let code = ayse.security(&id(&burak)).unwrap().safety_number;
    assert!(code.is_some());
    assert_eq!(code, burak.security(&id(&ayse)).unwrap().safety_number);

    // Yeniden açılan istemci kaldığı yerden devam eder
    drop(burak);
    let burak = Client::new(&env("MIMIR_TEST_URL"), burak_store).unwrap();
    burak.start().unwrap();
    ayse.send(&chat, "orada mısın").unwrap();
    burak.sync().unwrap();
    assert_eq!(bodies(&burak, &chat).last().unwrap(), "orada mısın");

    // Eski zarf yeni bir kimlikle ya da olduğu gibi yeniden gönderilirse gösterilmez
    ayse.send(&chat, "tek sefer").unwrap();
    let (_, waiting) = raw(&burak, "GET", "api/messages/pending", Value::Null);
    let envelope = waiting.as_array().unwrap().last().unwrap()["content"].clone();
    burak.sync().unwrap();
    let before = bodies(&burak, &chat);
    let (status, _) = raw(&ayse, "POST", &path, json!({ "content": envelope }));
    assert_eq!(status, 201);
    burak.sync().unwrap();
    let after = burak.messages(&chat, None).unwrap();
    assert_eq!(after.len(), before.len() + 1);
    assert!(after.last().unwrap().status == "unreadable" && after.last().unwrap().body.is_empty());

    // İkinci cihaz: onaylanana kadar karşı taraf ona güvenmez, mesajı da kaybolmaz
    let (laptop, _) = device("ayse");
    laptop.refresh_conversations().unwrap();
    laptop.send(&chat, "yeni bilgisayardan").unwrap();
    let blocked = burak.sync().unwrap();
    assert_eq!((blocked.received, blocked.blocked), (0, vec![id(&ayse)]));
    burak.send(&chat, "eski telefona").unwrap();
    assert_eq!(ayse.sync().unwrap().received, 1, "bekleyen mesaj ötekileri durdurmamalı");
    ayse.sync().unwrap();
    assert!(!bodies(&ayse, &chat).contains(&"yeni bilgisayardan".to_owned()), "onaysız cihaz öbürüne kopya göndermemeli");

    // İki cihaz da öbürünü tanımaz; ikisinde aynı kod görünür ve her birinde bir onay yeter.
    let waiting = |c: &Client| c.security(&id(c)).unwrap().devices.into_iter().find(|d| !d.trusted).expect("onay bekleyen cihaz");
    let (new, old) = (waiting(&ayse), waiting(&laptop));
    assert!(ayse.own_devices_waiting().unwrap() && laptop.own_devices_waiting().unwrap());
    assert!(new.code.is_some() && new.code == old.code, "{:?} {:?}", new.code, old.code);
    ayse.approve_own_device(&new.device_id, &new.curve25519).unwrap();
    laptop.approve_own_device(&old.device_id, &old.curve25519).unwrap();
    assert!(!ayse.own_devices_waiting().unwrap() && !laptop.own_devices_waiting().unwrap());
    assert_eq!(burak.security(&id(&ayse)).unwrap().trust, "trusted");
    assert_eq!(burak.sync().unwrap().received, 1);
    assert!(bodies(&burak, &chat).contains(&"yeni bilgisayardan".to_owned()));
    laptop.send(&chat, "artık ikimizdeyiz").unwrap();
    burak.sync().unwrap();
    ayse.sync().unwrap();
    assert!(bodies(&ayse, &chat).contains(&"artık ikimizdeyiz".to_owned()));
    burak.send(&chat, "ikinize de").unwrap();
    laptop.sync().unwrap();
    ayse.sync().unwrap();
    assert_eq!(bodies(&laptop, &chat).last().unwrap(), "ikinize de");
    assert_eq!(bodies(&ayse, &chat).last().unwrap(), "ikinize de");

    // Bütün cihazları değişen kişiye onaysız gönderilmez
    ayse.logout().unwrap();
    laptop.logout().unwrap();
    let (replaced, _) = device("ayse");
    assert_eq!(burak.security(&id(&replaced)).unwrap().trust, "changed");
    assert!(matches!(burak.send(&chat, "kim bu"), Err(Error::NeedsApproval)));
    let failed = burak.messages(&chat, None).unwrap().pop().unwrap();
    assert_eq!(failed.status, "failed");
    let shown = burak.security(&id(&replaced)).unwrap();
    burak.trust_devices(&id(&replaced), &[shown.devices[0].curve25519.clone()]).unwrap();
    burak.retry(&failed.id).unwrap();
    replaced.sync().unwrap();
    assert_eq!(bodies(&replaced, &chat).last().unwrap(), "kim bu");
    // Onaysız kalan cihaz, sonraki sınamalarda gruba girip Ayşe'nin yazmasını durdurmasın.
    replaced.logout().unwrap();
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn yonetici_davet_eder_ve_uye_onaylar() {
    let (admin, _) = device("yonetici");
    let ayse = shared("ayse");
    assert!(admin.me().unwrap().is_admin);
    assert!(!ayse.me().unwrap().is_admin);
    assert!(ayse.pending_users().is_err(), "yetkiyi sunucu denetlemeli");

    let invite = admin.create_invitation("deneme", 3).unwrap();
    let listed = admin.invitations().unwrap();
    assert_eq!(listed[0].status, "Active");
    assert_eq!(listed[0].note.as_deref(), Some("deneme"));
    assert_eq!(listed[0].expires_at_ms, invite.expires_at_ms);

    let name = format!("yeni{}", std::process::id());
    let (email, password) = (format!("{name}@example.com"), env("MIMIR_TEST_PASSWORD"));
    assert!(admin.register("yanlis-kod", &email, &name, &password).is_err());
    admin.register(&format!(" {} ", invite.token), &email, &name, &password).unwrap();
    assert!(admin.register(&invite.token, &email, &name, &password).is_err(), "davet tek kullanımlık");
    admin.forgot_password(&name).unwrap();
    assert!(admin.reset_password(&name, "yanlis", &password).unwrap_err().to_string().contains("Kod geçersiz"));
    let used = admin.invitations().unwrap();
    assert_eq!((used[0].status.as_str(), used[0].redeemed_by.as_deref()), ("Used", Some(name.as_str())));

    // E-posta doğrulanmadan kimse onay listesine düşmez; düşen varsa onaylanınca listeden çıkar.
    for user in admin.pending_users().unwrap() {
        admin.decide_user(&user.id, true).unwrap();
    }
    assert!(admin.pending_users().unwrap().is_empty());

    admin.create_invitation("", 1).unwrap();
    let id = admin.invitations().unwrap()[0].id.clone();
    admin.revoke_invitation(&id).unwrap();
    assert_eq!(admin.invitations().unwrap()[0].status, "Expired");
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn canli_olay_gelir_ve_acik_arama_reddedilir() {
    let cem = shared("cem");
    let burak = shared("burak");
    let base = burak.base().to_owned();
    let token = burak.access_token().unwrap();
    let connected = Arc::new(AtomicBool::new(false));
    let flag = connected.clone();
    let listener = std::thread::spawn(move || {
        let mut got = None;
        listen(&base, &token, |event| match event {
            Event::Connected => {
                flag.store(true, Ordering::SeqCst);
                true
            }
            Event::Server(name, value) if name == "MessageReceived" => {
                got = Some(value);
                false
            }
            Event::Server(..) | Event::Idle => true,
        })
        .unwrap();
        got.unwrap()
    });
    for _ in 0..50 {
        if connected.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(500));
    // Sohbet, dinleyici bağlandıktan sonra açılır: ilk mesaj da canlı düşmeli.
    let chat = cem.open_direct(&id(&burak)).unwrap();
    cem.send(&chat, "canlı").unwrap();
    let event = listener.join().unwrap();
    assert_eq!(event["conversationId"], chat.as_str());
    assert!(event["content"].as_str().unwrap().starts_with("mimir-e2ee:2:"));

    // Arama teklifi: açık metin reddedilir, şifreli olan kısa süre bekletilir
    let pending = |c: &Client| raw(c, "GET", "api/call/pending", Value::Null);
    hub(&cem, "OfferCall", &id(&burak), "v=0 açık SDP");
    assert_eq!(pending(&burak).0, 204);
    hub(&cem, "OfferCall", &id(&burak), "mimir-e2ee:2:{}");
    let (status, offer) = pending(&burak);
    assert_eq!((status, offer["callerUsername"].as_str()), (200, Some("cem")));
    hub(&burak, "RejectCall", &id(&cem), "");
    assert_eq!(pending(&burak).0, 204);
}

/// Sunucu yöntemini çağırır ve yanıtını bekler.
fn hub(client: &Client, method: &str, to: &str, payload: &str) {
    use tungstenite::{client::IntoClientRequest, Message};
    let url = format!("{}hubs/dm", client.base().replacen("http", "ws", 1));
    let mut request = url.into_client_request().unwrap();
    let bearer = format!("Bearer {}", client.access_token().unwrap()).parse().unwrap();
    request.headers_mut().insert("Authorization", bearer);
    let (mut socket, _) = tungstenite::connect(request).unwrap();
    socket.send(Message::text("{\"protocol\":\"json\",\"version\":1}\u{1e}")).unwrap();
    let arguments = if payload.is_empty() { json!([to]) } else { json!([to, payload]) };
    let call = json!({ "type": 1, "invocationId": "1", "target": method, "arguments": arguments });
    socket.send(Message::text(format!("{call}\u{1e}"))).unwrap();
    while !socket.read().unwrap().into_text().unwrap().contains("\"invocationId\":\"1\"") {}
    let _ = socket.close(None);
}

/// Oda: saat herkeste aynı, yarış turla birlikte ilerler, yetki sunucuda denetlenir.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn pomodoro_odasi() {
    let ayse = shared("ayse");
    let burak = shared("burak");
    let cem = shared("cem");
    let room = ayse.create_group("Çalışma", &[id(&burak)], true).unwrap();
    let ordinary = ayse.create_group("Sohbet", &[id(&burak)], false).unwrap();
    let find = |c: &Client, id: &str| c.conversations().unwrap().into_iter().find(|v| v.id == id).unwrap();
    burak.refresh_conversations().unwrap();
    assert!(find(&burak, &room).pomodoro && !find(&burak, &ordinary).pomodoro);

    let act = |c: &Client, action: &str, value: Value| c.room(&room, action, value);
    let state = |c: &Client| act(c, "state", Value::Null).unwrap();
    assert!(act(&cem, "state", Value::Null).is_err(), "üye olmayan odayı göremez");
    assert!(ayse.room(&ordinary, "join", Value::Null).is_err(), "sıradan grupta oda yoktur");
    assert!(act(&burak, "start", Value::Null).is_err(), "odada oturmayan başlatamaz");

    act(&burak, "join", Value::Null).unwrap();
    let s = act(&burak, "start", Value::Null).unwrap();
    assert_eq!((s["phase"].as_str(), s["round"].as_u64()), (Some("Focus"), Some(1)));
    act(&burak, "goal", json!({ "goal": "Deneme çöz" })).unwrap();
    std::thread::sleep(Duration::from_millis(2100));
    let s = act(&ayse, "join", Value::Null).unwrap();
    let gap = s["secondsLeft"].as_i64().unwrap() - state(&burak)["secondsLeft"].as_i64().unwrap();
    assert!((0..=1).contains(&gap) && s["secondsLeft"].as_i64().unwrap() < 1500);
    assert_eq!(s["seats"][0]["goal"], "Deneme çöz");
    assert_eq!(s["race"][0]["username"], "burak");
    assert!(s["race"][0]["seconds"].as_i64().unwrap() >= 2);
    assert_eq!(s["race"][0]["streakDays"], 1);

    // Odaktayken gelen mesaj kaydedilir ama haber verilmez
    ayse.send(&room, "sessiz").unwrap();
    assert_eq!(burak.sync().unwrap().received, 0);
    assert_eq!(bodies(&burak, &room), ["sessiz"]);
    ayse.send(&ordinary, "sesli").unwrap();
    assert_eq!(burak.sync().unwrap().received, 1);

    // Yetki
    assert!(act(&burak, "pause", Value::Null).is_err());
    assert!(act(&burak, "manager", json!({ "userId": id(&burak), "canRunTimer": true })).is_err());
    act(&ayse, "manager", json!({ "userId": id(&burak), "canRunTimer": true })).unwrap();
    let s = act(&burak, "pause", Value::Null).unwrap();
    assert_eq!(s["paused"], true);
    let left = s["secondsLeft"].as_i64().unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(state(&ayse)["secondsLeft"].as_i64(), Some(left));
    assert_eq!(act(&burak, "start", Value::Null).unwrap()["paused"], false);

    // Mola, sonra yeni tur; hedef yeni turda temizlenir
    let s = act(&burak, "skip", Value::Null).unwrap();
    assert_eq!(s["phase"], "ShortBreak");
    let s = act(&burak, "goalResult", json!({ "done": true })).unwrap();
    assert!(s["seats"].as_array().unwrap().iter().any(|v| v["goalDone"] == true));
    let s = act(&burak, "skip", Value::Null).unwrap();
    assert_eq!((s["phase"].as_str(), s["round"].as_u64()), (Some("Focus"), Some(2)));
    assert!(s["seats"].as_array().unwrap().iter().all(|v| v["goal"].is_null()));

    act(&burak, "settings", json!({ "focusMinutes": 50, "shortBreakMinutes": 10, "longBreakMinutes": 20, "roundsPerSet": 2, "weeklyGoalMinutes": 600 })).unwrap();
    assert!(act(&burak, "settings", json!({ "focusMinutes": 0, "shortBreakMinutes": 10, "longBreakMinutes": 20, "roundsPerSet": 2, "weeklyGoalMinutes": 0 })).is_err());
    let s = act(&burak, "settings", json!({ "focusMinutes": 40, "shortBreakMinutes": 10, "longBreakMinutes": 20, "roundsPerSet": 2, "weeklyGoalMinutes": 600, "restartPhase": true })).unwrap();
    assert!((2390..=2400).contains(&s["secondsLeft"].as_i64().unwrap()));
    assert_eq!(act(&burak, "skip", Value::Null).unwrap()["phase"], "LongBreak");

    // Son kişi çıkınca sayaç durur, kazanılan süre kalır
    act(&ayse, "leave", Value::Null).unwrap();
    let s = act(&burak, "leave", Value::Null).unwrap();
    assert_eq!((s["phase"].as_str(), s["seated"].as_bool()), (Some("Idle"), Some(false)));
    assert!(s["groupSeconds"].as_i64().unwrap() >= 2);

    // Takvim hatırlatır ama sayaca dokunmaz; oturumu yönetici başlatır
    let soon = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64 + 2500;
    let calendar = act(&ayse, "addSession", json!({ "atMs": soon, "rounds": 1 })).unwrap();
    let session = calendar["sessions"][0]["id"].clone();
    let calendar = act(&burak, "voteSession", json!({ "sessionId": session, "joining": true })).unwrap();
    assert_eq!(calendar["sessions"][0]["joining"].as_array().unwrap().len(), 2);
    act(&burak, "join", Value::Null).unwrap();
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(state(&burak)["phase"], "Idle");
    act(&ayse, "startSession", json!({ "sessionId": session })).unwrap();
    let s = state(&burak);
    assert_eq!((s["phase"].as_str(), s["stopAfterRound"].as_u64()), (Some("Focus"), Some(1)));
    assert_eq!(act(&burak, "skip", Value::Null).unwrap()["phase"], "Idle");
    assert!(act(&ayse, "deleteSession", json!({ "sessionId": session })).unwrap()["sessions"].as_array().unwrap().is_empty());

    assert!(act(&burak, "cheer", json!({ "emoji": "ates" })).is_ok());
    assert!(act(&burak, "cheer", json!({ "emoji": "istenmeyen metin" })).is_err());

    // Gruptan çıkarılan odadan da kalkar
    let (status, _) = raw(&ayse, "DELETE", &format!("api/conversations/{room}/members/{}", id(&burak)), Value::Null);
    assert_eq!(status, 204);
    assert!(state(&ayse)["seats"].as_array().unwrap().is_empty());
    assert!(act(&burak, "state", Value::Null).is_err());
}

/// Seviye: puanı sunucu verir, hedefi yalnızca kişinin kendisi görür.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn pomodoro_seviyesi() {
    let ayse = shared("ayse");
    let burak = shared("burak");
    let room = ayse.create_group("Seviye", &[id(&burak)], true).unwrap();
    let mine = |c: &Client| c.room(&room, "state", Value::Null).unwrap()["levels"]["mine"].clone();

    let s = ayse.room(&room, "dailyGoal", json!({ "minutes": 50, "points": 5000 })).unwrap();
    let level = &s["levels"]["mine"];
    assert_eq!((level["level"].as_u64(), level["goalMinutes"].as_u64(), level["goalBonus"].as_u64()), (Some(1), Some(50), Some(10)));
    assert_eq!(mine(&burak)["goalMinutes"], 0);

    // Küçültülen hedef bugün geçerli olmaz
    ayse.room(&room, "dailyGoal", json!({ "minutes": 15 })).unwrap();
    assert_eq!((mine(&ayse)["goalMinutes"].as_u64(), mine(&ayse)["tomorrowGoalMinutes"].as_u64()), (Some(50), Some(15)));
    assert!(ayse.room(&room, "dailyGoal", json!({ "minutes": 1 })).is_err());

    // Başlat/bitir puan getirmez, süren tur bugünün süresinde görünür
    ayse.room(&room, "join", Value::Null).unwrap();
    for _ in 0..3 {
        ayse.room(&room, "start", Value::Null).unwrap();
        ayse.room(&room, "stop", Value::Null).unwrap();
    }
    ayse.room(&room, "start", Value::Null).unwrap();
    std::thread::sleep(Duration::from_millis(2100));
    let level = mine(&ayse);
    assert_eq!(level["points"], 0);
    assert!(level["todaySeconds"].as_i64().unwrap() >= 2);
    ayse.room(&room, "leave", Value::Null).unwrap();
}

/// Dersler ve hedefler: liste kişiye özeldir, seçilen hedef gruba görünür, "bitti" listede de tikler.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn pomodoro_dersleri() {
    let ayse = shared("ayse");
    let burak = shared("burak");
    let room = ayse.create_group("Ders odası", &[id(&burak)], true).unwrap();
    let state = |client: &Client| client.room(&room, "state", Value::Null).unwrap();

    let s = ayse.room(&room, "addLesson", json!({ "name": "Matematik" })).unwrap();
    let lesson = s["lessons"]["items"].as_array().unwrap().last().unwrap()["id"].clone();
    let s = ayse.room(&room, "addTask", json!({ "text": "Türev 20 soru", "lessonId": lesson })).unwrap();
    let task = s["lessons"]["tasks"].as_array().unwrap().iter().find(|t| t["lessonId"] == lesson).unwrap()["id"].clone();
    ayse.room(&room, "renameLesson", json!({ "lessonId": lesson, "name": "Analiz" })).unwrap();

    ayse.room(&room, "join", Value::Null).unwrap();
    let s = ayse.room(&room, "goal", json!({ "goal": null, "taskId": task })).unwrap();
    assert_eq!((&s["lessons"]["taskId"], &s["lessons"]["lessonId"]), (&task, &lesson));
    ayse.room(&room, "start", Value::Null).unwrap();
    std::thread::sleep(Duration::from_millis(2100));

    let seen = state(&burak);
    assert_eq!(seen["seats"][0]["goal"], "Türev 20 soru");
    assert!(!seen.to_string().contains("Analiz"));
    assert!(burak.room(&room, "tickTask", json!({ "taskId": task, "done": true })).is_err());
    assert!(burak.room(&room, "deleteLesson", json!({ "lessonId": lesson })).is_err());

    let s = ayse.room(&room, "goalResult", json!({ "done": true })).unwrap();
    let find = |s: &Value, list: &str, id: &Value| s["lessons"][list].as_array().unwrap().iter().find(|x| x["id"] == *id).cloned();
    assert_eq!(find(&s, "tasks", &task).unwrap()["done"], true);
    assert!(find(&s, "items", &lesson).unwrap()["totalSeconds"].as_i64().unwrap() >= 2);
    let s = ayse.room(&room, "pickLesson", json!({ "lessonId": null })).unwrap();
    assert!(s["lessons"]["lessonId"].is_null());
    let s = ayse.room(&room, "tickTask", json!({ "taskId": task, "done": false })).unwrap();
    assert_eq!(find(&s, "tasks", &task).unwrap()["done"], false);
    ayse.room(&room, "tickTask", json!({ "taskId": task, "done": true })).unwrap();
    let s = ayse.room(&room, "clearTasks", json!({ "lessonId": lesson })).unwrap();
    assert!(find(&s, "tasks", &task).is_none());
    let s = ayse.room(&room, "addTask", json!({ "text": "Derssiz", "lessonId": null })).unwrap();
    let loose = s["lessons"]["tasks"].as_array().unwrap().iter().find(|t| t["text"] == "Derssiz").unwrap()["id"].clone();
    ayse.room(&room, "deleteTask", json!({ "taskId": loose })).unwrap();
    let s = ayse.room(&room, "deleteLesson", json!({ "lessonId": lesson })).unwrap();
    assert!(find(&s, "items", &lesson).is_none() && find(&s, "tasks", &loose).is_none());
    assert_eq!(ayse.room(&room, "deleteLesson", json!({ "lessonId": lesson })).unwrap_err().to_string(), "Bu ders ya da hedef artık listende yok.");
    ayse.room(&room, "leave", Value::Null).unwrap();
}

/// Arama: katılanlar görünür, bağlantı bilgisi yalnızca karşı tarafın cihazında açılır.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn grup_aramasi() {
    use mimir_client::background::{run, Update};
    let ayse = shared("ayse");
    let burak = shared("burak");
    let cem = shared("cem");
    ayse.start().unwrap();
    let group = ayse.create_group("Arama", &[id(&burak)], false).unwrap();
    let (first, second) = ("11111111-1111-4111-8111-111111111111", "22222222-2222-4222-8222-222222222222");
    let offer = json!({ "type": "offer", "sdp": "v=0" });

    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = {
        let (burak, stop) = (burak.clone(), stop.clone());
        std::thread::spawn(move || run(&burak, &stop, move |u| drop(tx.send(u))))
    };
    let wait = |want: &dyn Fn(&Update) -> bool| loop {
        let update = rx.recv_timeout(Duration::from_secs(20)).expect("beklenen haber gelmedi");
        if want(&update) {
            return update;
        }
    };
    wait(&|u| *u == Update::Online);

    assert!(cem.join_call(&group, first).is_err(), "üye olmayan katılamaz");
    ayse.join_call(&group, first).unwrap();
    wait(&|u| matches!(u, Update::Notice { kind, .. } if kind == "call"));
    assert!(ayse.signal_call(&group, first, &id(&burak), second, &offer).is_err(), "karşı taraf aramada değil");
    assert!(burak.join_call(&group, first).is_err(), "başkasının oturum kimliği alınamaz");
    let state = burak.join_call(&group, second).unwrap();
    assert_eq!(state["participants"].as_array().unwrap().len(), 2);

    ayse.signal_call(&group, first, &id(&burak), second, &offer).unwrap();
    let Update::Signal { signal } = wait(&|u| matches!(u, Update::Signal { .. })) else { unreachable!() };
    assert_eq!((&signal["signal"], signal["fromSession"].as_str()), (&offer, Some(first)));

    let path = format!("api/groups/{group}/call/{first}/signal");
    assert_eq!(raw(&ayse, "POST", &path, json!({ "toSessionId": second, "payload": "v=0 açık" })).0, 400);

    burak.beat_call(&group, second, true, false, false).unwrap();
    assert_eq!(ayse.group_call(&group).unwrap()["participants"][1]["muted"], true);
    ayse.beat_call(&group, first, false, false, true).unwrap();
    assert!(matches!(burak.beat_call(&group, second, true, true, true), Err(Error::Refused(409, _))));
    let state = ayse.group_call(&group).unwrap();
    assert_eq!((&state["participants"][1]["camera"], &state["participants"][1]["screen"]), (&json!(true), &json!(false)));
    burak.leave_call(&group, second).unwrap();
    assert_eq!(ayse.group_call(&group).unwrap()["participants"].as_array().unwrap().len(), 1);
    assert!(burak.beat_call(&group, second, false, false, false).is_err());
    ayse.leave_call(&group, first).unwrap();
    stop.store(true, Ordering::Relaxed);
    worker.join().unwrap();
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn cagri_calar_ve_biter() {
    use mimir_client::background::{run, Update};
    let ayse = shared("ayse");
    let burak = shared("burak");
    let chat = ayse.open_direct(&id(&burak)).unwrap();
    let (first, second) = ("33333333-3333-4333-8333-333333333333", "44444444-4444-4444-8444-444444444444");

    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = {
        let (burak, stop) = (burak.clone(), stop.clone());
        std::thread::spawn(move || run(&burak, &stop, move |u| drop(tx.send(u))))
    };
    let wait = |want: &dyn Fn(&Update) -> bool| loop {
        let update = rx.recv_timeout(Duration::from_secs(20)).expect("beklenen haber gelmedi");
        if want(&update) {
            return;
        }
    };
    let rings = |u: &Update| matches!(u, Update::Ringing { calls } if calls[0]["conversationId"] == chat.as_str());
    let settled = |u: &Update, why: &str| {
        matches!(u, Update::Settled { conversation_id, reason } if *conversation_id == chat && reason == why)
    };
    wait(&|u| *u == Update::Online);

    ayse.join_call(&chat, first).unwrap();
    wait(&|u| matches!(u, Update::Ringing { calls } if !calls.is_empty()) && rings(u));
    burak.decline_call(&chat).unwrap();
    wait(&|u| settled(u, "declined"));
    assert!(burak.ringing_calls().unwrap().is_empty());
    let refused = ayse.beat_call(&chat, first, false, false, false);
    assert!(matches!(&refused, Err(Error::Refused(404, code)) if code == "ended"), "{refused:?}");

    ayse.join_call(&chat, second).unwrap();
    wait(&|u| matches!(u, Update::Ringing { calls } if !calls.is_empty()) && rings(u));
    burak.join_call(&chat, first.replace('3', "5").as_str()).unwrap();
    wait(&|u| settled(u, "answered"));
    ayse.leave_call(&chat, second).unwrap();
    wait(&|u| settled(u, "ended"));
    stop.store(true, Ordering::Relaxed);
    worker.join().unwrap();
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn duz_grup_calismayi_surdurur() {
    let ayse = shared("ayse");
    let burak = shared("burak");
    let body = json!({ "type": "Group", "name": "Düz", "memberIds": [id(&burak)] });
    let (_, made) = raw(&ayse, "POST", "api/conversations", body);
    let chat = made["id"].as_str().unwrap().to_owned();
    ayse.refresh_conversations().unwrap();
    burak.refresh_conversations().unwrap();
    let first = ayse.send(&chat, "merhaba").unwrap();
    burak.sync().unwrap();
    burak.send(&chat, "selam").unwrap();
    ayse.sync().unwrap();
    ayse.edit(&first, "merhaba!").unwrap();
    burak.sync().unwrap();
    assert_eq!(bodies(&ayse, &chat), ["merhaba!", "selam"]);
    assert_eq!(bodies(&burak, &chat), ["merhaba!", "selam"]);
}

/// Kötü niyetli bir üye ne grubu bozabilir ne de kuyruğu taşırabilir.
#[test]
#[ignore = "çalışan bir sunucu ister"]
fn kuyruk_ve_zarf_sinirlari() {
    let (ayse, burak) = (shared("ayse"), shared("burak"));
    let group = json!({ "type": "Group", "name": "sınır", "memberIds": [id(&burak)] });
    let (_, reply) = raw(&ayse, "POST", "api/conversations", group);
    let path = format!("api/messages/{}", reply["id"].as_str().unwrap());

    let (status, reply) = raw(&ayse, "POST", &path, json!({ "content": "mimir-e2ee:2:{}" }));
    assert_eq!((status, reply["error"].as_str()), (400, Some("direct_envelope_in_group")));

    for _ in 0..40 {
        assert_eq!(raw(&ayse, "POST", &path, json!({ "content": "\"".repeat(64_000) })).0, 201);
    }
    let (_, page) = raw(&burak, "GET", "api/messages/pending?limit=500", Value::Null);
    let page = page.as_array().unwrap();
    assert!(!page.is_empty() && page.len() < 40, "sayfa boyutla sınırlanmalı: {}", page.len());
    let last = page.last().unwrap()["seq"].as_i64().unwrap();
    let (_, next) = raw(&burak, "GET", &format!("api/messages/pending?limit=5&after={last}"), Value::Null);
    assert!(next.as_array().unwrap().iter().all(|r| r["seq"].as_i64().unwrap() > last));
    assert_eq!(burak.sync().unwrap().received, 40);
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn grup_yonetimi() {
    let ayse = shared("ayse");
    let burak = shared("burak");
    let cem = shared("cem");
    // Anahtar paketi açılışta yayınlanır; paketsiz cihaz gruba eklenemez.
    for client in [&ayse, &burak, &cem] {
        client.start().unwrap();
    }
    let has = |c: &Client, group: &str| {
        c.refresh_conversations().unwrap();
        c.conversations().unwrap().iter().any(|v| v.id == group)
    };
    let roles = |c: &Client, group: &str| -> Vec<(String, String)> {
        let mut list: Vec<_> = c.group(group).unwrap()["members"].as_array().unwrap().iter()
            .map(|m| (m["username"].as_str().unwrap().to_owned(), m["role"].as_str().unwrap().to_owned())).collect();
        list.sort();
        list
    };
    let role = |name: &str, role: &str| (name.to_owned(), role.to_owned());

    let group = ayse.create_group("Yönetim", &[id(&burak)], true).unwrap();
    assert!(burak.rename_group(&group, "Olmaz").is_err(), "sıradan üye ad değiştiremez");
    assert!(burak.delete_group(&group).is_err(), "sıradan üye silemez");
    assert!(cem.delete_group(&group).is_err(), "üye olmayan silemez");
    ayse.rename_group(&group, "Yeni ad").unwrap();
    assert!(ayse.conversations().unwrap().iter().any(|v| v.id == group && v.title == "Yeni ad"));
    ayse.add_member(&group, &id(&cem)).unwrap();
    assert!(ayse.add_member(&group, &id(&cem)).is_err());
    ayse.remove_member(&group, &id(&cem)).unwrap();
    assert!(!has(&cem, &group));
    ayse.add_member(&group, &id(&cem)).unwrap();

    // Sahip çıkınca grup sürer, sahiplik en eski üyeye geçer
    ayse.leave_group(&group).unwrap();
    assert!(!has(&ayse, &group));
    assert_eq!(roles(&burak, &group), [role("burak", "Owner"), role("cem", "Member")]);

    // Silinen grup herkesten, cihazdaki mesajlarıyla birlikte gider; odadaki de düşer
    cem.send(&group, "silinecek").unwrap();
    burak.sync().unwrap();
    assert_eq!(bodies(&burak, &group), ["silinecek"]);
    burak.room(&group, "join", Value::Null).unwrap();
    burak.room(&group, "start", Value::Null).unwrap();
    burak.delete_group(&group).unwrap();
    assert!(!has(&burak, &group) && !has(&cem, &group));
    assert!(bodies(&burak, &group).is_empty() && bodies(&cem, &group).is_empty());
    assert!(burak.group(&group).is_err() && burak.send(&group, "yok").is_err());

    // Son üye çıkınca grup kalmaz
    let last = ayse.create_group("Son", &[id(&burak)], false).unwrap();
    burak.leave_group(&last).unwrap();
    ayse.leave_group(&last).unwrap();
    assert!(!has(&ayse, &last));

    // Birebir sohbet silinemez
    let direct = ayse.open_direct(&id(&burak)).unwrap();
    assert_eq!(raw(&ayse, "DELETE", &format!("api/conversations/{direct}"), Value::Null).0, 400);

    // Arkadaşlıktan çıkarılan kişi yeni gruba alınamaz
    cem.remove_friend(&id(&burak)).unwrap();
    assert!(burak.friends().unwrap().iter().all(|f| f.username != "cem"));
    assert!(burak.create_group("Olmaz", &[id(&cem)], false).is_err());

    // Parola değişince bu cihaz yeniden parola sormadan çalışmayı sürdürür
    let old = env("MIMIR_TEST_PASSWORD");
    let new = format!("{old}-yeni");
    assert!(cem.change_password(&format!("{old}-yanlis"), &new).is_err());
    // Parola değişimi yeniden giriş yapar; giriş sınırı dolmuşsa beklenir.
    let change = |from: &str, to: &str| {
        let refused = |r: &mimir_client::Result<()>| matches!(r, Err(Error::Refused(429, _)));
        let mut outcome = cem.change_password(from, to);
        for _ in 0..7 {
            if !refused(&outcome) { break }
            std::thread::sleep(Duration::from_secs(10));
            // Sınıra yeniden girişte takılmışsa parola çoktan değişmiştir.
            outcome = match cem.login("cem", to) {
                Err(Error::Refused(401, _)) => cem.change_password(from, to),
                other => other.map(|_| ()),
            };
        }
        outcome.unwrap();
    };
    change(&old, &new);
    cem.refresh_conversations().unwrap();
    change(&new, &old);
    cem.refresh_conversations().unwrap();
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn hesap_silinir_grup_surer() {
    let (ayse, burak) = (shared("ayse"), shared("burak"));
    let (veda, store) = device("veda");
    let group = veda.create_group("Veda", &[id(&ayse), id(&burak)], false).unwrap();
    veda.send(&group, "gidiyorum").unwrap();
    for c in [&ayse, &burak] {
        c.sync().unwrap();
        assert!(bodies(c, &group).contains(&"gidiyorum".to_owned()));
    }

    let wrong = env("MIMIR_TEST_PASSWORD").to_uppercase() + "x";
    let refused = veda.delete_account(&wrong).unwrap_err();
    assert!(refused.to_string().contains("parola"), "{refused}");
    assert!(veda.me().is_some(), "yanlış parola oturumu kapattı");

    veda.delete_account(&env("MIMIR_TEST_PASSWORD")).unwrap();
    assert!(veda.me().is_none());
    assert!(store.get::<String>("machine").unwrap().is_none(), "cihazdaki kimlik kaldı");
    assert!(ayse.friends().unwrap().iter().all(|f| f.username != "veda"));

    // Kalanlar sohbeti sürdürür; eski mesaj onlarda durur.
    ayse.sync().unwrap();
    ayse.send(&group, "biz buradayız").unwrap();
    burak.sync().unwrap();
    let seen = bodies(&burak, &group);
    assert!(seen.contains(&"gidiyorum".to_owned()) && seen.contains(&"biz buradayız".to_owned()), "{seen:?}");
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn profil_fotografi() {
    const JPEG: &str = "/9j/4AAHSkZJRgD/wAALCABAAEABAREA/9oACAEBAAA/AAECA//Z";
    // cem ile burak'ın arkadaşlığını başka bir sınama bitiriyor.
    let ayse = shared("ayse");
    let burak = shared("burak");
    burak.open_direct(&id(&ayse)).unwrap();
    let seen = |refresh| burak.avatars(refresh).unwrap().into_iter().find(|a| a.username == "ayse");

    ayse.set_avatar(JPEG).unwrap();
    let mine = ayse.avatars(false).unwrap().into_iter().find(|a| a.username == "ayse").unwrap();
    assert_eq!(seen(true).unwrap().jpeg, mine.jpeg);
    assert_eq!(seen(false).unwrap().jpeg, mine.jpeg, "indirilen fotoğraf saklanmadı");
    assert_eq!(ayse.avatars(true).unwrap().iter().find(|a| a.username == "ayse").unwrap().jpeg, mine.jpeg);

    // Sunucudaki bayt fotoğrafı ele vermez.
    let (_, stored) = raw(&burak, "GET", &format!("api/avatars/{}", id(&ayse)), Value::Null);
    let stored = stored["data"].as_str().unwrap().to_owned();
    assert!(!stored.starts_with("/9j/") && !stored.contains(&mine.jpeg[8..24]), "fotoğraf sunucuda açık duruyor");

    // Yeni fotoğraf yeni anahtarla gelir.
    let first = mine.version;
    ayse.set_avatar(JPEG).unwrap();
    let next = seen(true).unwrap();
    assert!(next.version != first && next.jpeg == mine.jpeg);
    assert!(ayse.set_avatar("AAAA").is_err());
    ayse.remove_avatar().unwrap();
    assert!(seen(true).is_none() && seen(false).is_none());
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn pomodoro_panosu() {
    let ayse = shared("ayse");
    let burak = shared("burak");
    let room = ayse.create_group("Pano", &[id(&burak)], true).unwrap();
    let card = |board: &Value, title: &str| {
        board["cards"].as_array().unwrap().iter().find(|c| c["title"] == title).unwrap_or_else(|| panic!("{title} panoda yok")).clone()
    };

    let board = ayse
        .room(&room, "addCard", json!({ "title": "Türev", "state": "Todo", "priority": 1, "assigneeId": id(&ayse), "dueOn": "2020-01-01" }))
        .unwrap();
    let turev = card(&board, "Türev")["id"].clone();
    assert_eq!(card(&burak.room(&room, "board", Value::Null).unwrap(), "Türev")["dueOn"], "2020-01-01", "kartı grup görür");
    assert_eq!(ayse.room(&room, "state", Value::Null).unwrap()["dueCards"], 1);

    ayse.room(&room, "join", Value::Null).unwrap();
    assert_eq!(ayse.room(&room, "start", Value::Null).unwrap()["askGoal"], true);
    let chosen = ayse.room(&room, "goal", json!({ "cardId": turev })).unwrap();
    assert_eq!((&chosen["askGoal"], &chosen["goalCardId"]), (&json!(false), &turev));
    assert_eq!(card(&burak.room(&room, "board", Value::Null).unwrap(), "Türev")["state"], "Doing");

    let board = burak.room(&room, "editCard", json!({ "cardId": turev, "title": "Türev 20 soru", "state": "Doing", "priority": 2, "tags": ["Matematik"] })).unwrap();
    assert!(card(&board, "Türev 20 soru")["dueOn"].is_null(), "tarih kaldırılabilir");
    assert_eq!(board["tags"], json!(["Matematik"]));
    let board = burak.room(&room, "moveCard", json!({ "cardId": turev, "state": "Done" })).unwrap();
    assert_eq!(card(&board, "Türev 20 soru")["state"], "Done");

    let book = burak.room(&room, "logbook", Value::Null).unwrap();
    let people = book["sessions"][0]["people"].as_array().unwrap();
    assert_eq!((people.len(), &people[0]["username"]), (1, &json!("ayse")), "defterde yalnızca odada kalan yazar");

    assert!(burak.room(&room, "deleteCard", json!({ "cardId": turev })).is_err(), "başkasının kartı silinmez");
    assert!(ayse.room(&room, "deleteCard", json!({ "cardId": turev })).unwrap()["cards"].as_array().unwrap().is_empty());
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn arkadaslik_kodu_ve_anahtari() {
    use mimir_client::background::{run, Update};
    let sema = shared("sema");
    let sinan = shared("sinan");
    let friends = |a: &Client, b: &Client| a.friends().unwrap().iter().any(|f| f.user_id == id(b));
    sema.remove_friend(&id(&sinan)).unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = {
        let (sema, stop) = (sema.clone(), stop.clone());
        std::thread::spawn(move || run(&sema, &stop, move |u| drop(tx.send(u))))
    };
    let wait = |want: Update| while rx.recv_timeout(Duration::from_secs(20)).expect("beklenen haber gelmedi") != want {};
    wait(Update::Online);

    // Bağlantı istek bırakır, QR hemen arkadaş yapar; ikisi de tek kullanımlıktır.
    let link = sema.create_friend_code(false).unwrap();
    assert!(link.qr.is_empty() && link.expires_at_ms > 0);
    sinan.add_friend(&link.url).unwrap();
    wait(Update::FriendCode { username: "sinan".into(), friends: false });
    let outgoing = sinan.friend_requests().unwrap();
    assert!(outgoing.iter().any(|r| r.other_username == "sema" && r.direction == "Outgoing"));
    let qr = sema.create_friend_code(true).unwrap();
    assert!(qr.qr.len() >= 21 && qr.qr.iter().all(|row| row.len() == qr.qr.len()));
    sinan.add_friend(&qr.url).unwrap();
    wait(Update::FriendCode { username: "sinan".into(), friends: true });
    assert!(friends(&sema, &sinan) && friends(&sinan, &sema));
    assert!(sinan.add_friend(&qr.url).is_err());

    // Yazıyor haberi açık bağlantıdan gider; yalnızca son hâl kalır.
    let chat = sema.open_direct(&id(&sinan)).unwrap();
    let heard = {
        let (base, token) = (sinan.base().to_owned(), sinan.access_token().unwrap());
        let (tx, heard) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            listen(&base, &token, |event| match event {
                Event::Connected => tx.send(Value::Null).is_ok(),
                Event::Server(name, value) if name == "Typing" => tx.send(value).is_ok() && false,
                _ => true,
            })
        });
        heard
    };
    heard.recv_timeout(Duration::from_secs(20)).unwrap();
    sema.typing(&chat, true);
    let event = heard.recv_timeout(Duration::from_secs(5)).expect("yazıyor haberi gelmedi");
    assert_eq!((&event["conversationId"], &event["isTyping"]), (&json!(chat), &json!(true)));
    stop.store(true, Ordering::Relaxed);
    worker.join().unwrap();

    let old = sema.me().unwrap().friend_key;
    let key = sema.regenerate_friend_key().unwrap();
    assert!(old.as_ref() != Some(&key));
    assert_eq!(sema.account().unwrap().friend_key.as_ref(), Some(&key), "yeni anahtar saklanmadı");
    assert_eq!(sema.profile().unwrap().friend_key, Some(key));
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn son_gorulme_paylasilir_ya_da_gizlenir() {
    let sema = shared("sema");
    let sinan = shared("sinan");
    let seen = || sinan.friends().unwrap().into_iter().find(|f| f.user_id == id(&sema)).unwrap();
    let visit = || {
        let mut connected = false;
        listen(sema.base(), &sema.access_token().unwrap(), |event| {
            connected |= event == Event::Connected;
            !connected
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(500));
    };
    sema.set_privacy(Some(true), None).unwrap();
    visit();
    assert!(seen().last_seen_at_ms.is_some_and(|ms| ms > 0));

    sema.set_privacy(Some(false), None).unwrap();
    let profile = sema.profile().unwrap();
    assert!(!profile.share_last_seen && profile.share_read_receipts, "yalnızca verilen ayar değişmeli");
    visit();
    assert_eq!(seen().last_seen_at_ms, None);
    sema.set_privacy(Some(true), None).unwrap();
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn coken_baglanti_yeniden_kurulur() {
    use mimir_client::background::{run, Update};
    let deniz = shared("deniz");
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = {
        let (deniz, stop) = (deniz.clone(), stop.clone());
        std::thread::spawn(move || {
            let crashed = AtomicBool::new(false);
            run(&deniz, &stop, move |update| {
                let first = update == Update::Online && !crashed.swap(true, Ordering::Relaxed);
                tx.send(update).unwrap();
                assert!(!first, "bilerek çökertildi");
            });
        })
    };
    let mut seen = Vec::new();
    while seen.iter().filter(|u| **u == Update::Online).count() < 2 {
        let update = rx.recv_timeout(Duration::from_secs(20)).expect("bağlantı yeniden kurulmadı");
        if matches!(update, Update::Online | Update::Offline { .. }) {
            seen.push(update);
        }
    }
    assert!(matches!(seen[..], [Update::Online, Update::Offline { .. }, Update::Online]), "{seen:?}");
    assert!(deniz.online());
    stop.store(true, Ordering::Relaxed);
    worker.join().unwrap();
    assert!(!deniz.online());
}
