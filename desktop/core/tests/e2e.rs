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
    client.login(username, &env("MIMIR_TEST_PASSWORD")).unwrap();
    (client, store)
}

fn id(client: &Client) -> String {
    client.me().unwrap().id
}

fn bodies(client: &Client, conversation: &str) -> Vec<String> {
    client.messages(conversation, None).unwrap().into_iter().map(|m| m.body).collect()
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

/// Tek akış: adımlar birbirinin bıraktığı durumu kullanır.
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
    assert!(ayse.sync().unwrap().blocked.contains(&id(&ayse)), "kendi yeni cihazı da onay bekler");

    let own = ayse.security(&id(&ayse)).unwrap();
    let new = own.devices.iter().find(|d| !d.trusted).expect("onay bekleyen cihaz");
    ayse.approve_own_device(&new.device_id, &new.curve25519).unwrap();
    assert_eq!(burak.security(&id(&ayse)).unwrap().trust, "trusted");
    assert_eq!(burak.sync().unwrap().received, 1);
    assert!(bodies(&burak, &chat).contains(&"yeni bilgisayardan".to_owned()));
    ayse.sync().unwrap();
    assert!(bodies(&ayse, &chat).contains(&"yeni bilgisayardan".to_owned()));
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
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn yonetici_davet_eder_ve_uye_onaylar() {
    let (admin, _) = device("yonetici");
    let (ayse, _) = device("ayse");
    assert!(admin.me().unwrap().is_admin);
    assert!(!ayse.me().unwrap().is_admin);
    assert!(ayse.pending_users().is_err(), "yetkiyi sunucu denetlemeli");

    let invite = admin.create_invitation("deneme", 3).unwrap();
    let listed = admin.invitations().unwrap();
    assert_eq!(listed[0].status, "Active");
    assert_eq!(listed[0].note.as_deref(), Some("deneme"));
    assert_eq!(listed[0].expires_at_ms, invite.expires_at_ms);

    let name = format!("yeni{}", std::process::id());
    let (status, _) = raw(
        &admin,
        "POST",
        "api/auth/register",
        json!({ "invitationToken": invite.token, "username": name, "email": format!("{name}@example.com"),
                "password": env("MIMIR_TEST_PASSWORD") }),
    );
    assert_eq!(status, 200);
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
    let (cem, _) = device("cem");
    let (burak, _) = device("burak");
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
