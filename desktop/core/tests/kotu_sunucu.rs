//! Düşmanca davranan sunucu ve kişilere karşı istemci sınamaları. Sunucu aynı süreçte
//! çalışan küçük bir taklittir: gerçek sunucunun vermeyeceği yanıtları da verebilir.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use mimir_client::{Client, Store};
use mimir_crypto::{ClaimedKey, CryptoMachine, DirectoryDevice, Item, ItemKind};
use serde_json::{json, Value};

const BEN: &str = "aaaaaaaa-0000-0000-0000-000000000001";
const BERK: &str = "bbbbbbbb-0000-0000-0000-000000000002";
const CEM: &str = "cccccccc-0000-0000-0000-000000000003";
const SOHBET: &str = "dddddddd-0000-0000-0000-000000000004";
const GRUP: &str = "eeeeeeee-0000-0000-0000-000000000005";

struct World {
    machines: Vec<(String, Arc<CryptoMachine>)>,
    own: Value,
    own_keys: Vec<Value>,
    conversations: Value,
    pending: Vec<Value>,
    /// Sayfa sınırını bilmeyen eski sunucuyu taklit eder.
    ignores_cursor: bool,
    sent: Vec<(String, Value)>,
    created: String,
    fallback_uploads: u32,
    store: Arc<Store>,
}

type Shared = Arc<Mutex<World>>;

fn listing(user: &str, m: &CryptoMachine) -> Value {
    let keys = m.identity_keys();
    json!({ "deviceId": format!("{user}-{}", &keys.curve25519[..4]), "curve25519": keys.curve25519,
        "ed25519": keys.ed25519, "label": "Telefon", "signature": m.registration_signature(), "approvedBy": null })
}

fn query(path: &str, name: &str) -> Option<i64> {
    path.split(['?', '&']).find_map(|p| p.strip_prefix(name)?.strip_prefix('=')?.parse().ok())
}

fn answer(world: &mut World, method: &str, path: &str, body: Value) -> (u16, Value) {
    match (method, path.split('?').next().unwrap()) {
        ("POST", "/api/auth/login") => (200, json!({ "accessToken": "a", "refreshToken": "r", "accessExpiresAt": "2099-01-01T00:00:00Z" })),
        ("GET", "/api/me") => (200, json!({ "id": BEN, "username": "ben", "friendKey": null })),
        ("POST", "/api/keys/devices") => {
            world.own = json!({ "deviceId": "own", "curve25519": body["curve25519"], "ed25519": body["ed25519"],
                "label": "x", "signature": body["signature"], "approvedBy": null });
            (200, json!({ "deviceId": "own", "oneTimeKeyCount": world.own_keys.len(), "hasFallbackKey": world.fallback_uploads > 0 }))
        }
        ("POST", "/api/keys/devices/own/one-time-keys") => {
            world.own_keys.extend(body["keys"].as_array().unwrap().iter().cloned());
            (204, Value::Null)
        }
        ("PUT", "/api/keys/devices/own/fallback-key") => {
            world.fallback_uploads += 1;
            (204, Value::Null)
        }
        ("GET", "/api/conversations") => (200, world.conversations.clone()),
        ("POST", "/api/conversations") => (200, json!({ "id": world.created, "type": "Dm" })),
        ("GET", "/api/messages/pending") => {
            let limit = query(path, "limit").unwrap_or(200) as usize;
            let after = if world.ignores_cursor { 0 } else { query(path, "after").unwrap_or(0) };
            let rows: Vec<_> =
                world.pending.iter().filter(|p| p["seq"].as_i64().unwrap() > after).take(limit).cloned().collect();
            (200, rows.into())
        }
        ("POST", "/api/messages/ack") => {
            let done = body["seqs"].as_array().unwrap().clone();
            world.pending.retain(|p| !done.contains(&p["seq"]));
            (204, Value::Null)
        }
        ("GET", p) if p.starts_with("/api/keys/users/") => {
            let user = p.split('/').nth(4).unwrap();
            let mut list: Vec<Value> =
                world.machines.iter().filter(|(u, _)| u == user).map(|(u, m)| listing(u, m)).collect();
            if user == BEN {
                list.push(world.own.clone());
            } else if list.is_empty() {
                return (404, json!({ "error": "user_not_found" }));
            }
            (200, list.into())
        }
        ("POST", p) if p.ends_with("/claim") => {
            let user = p.split('/').nth(4).unwrap();
            let device = path.split("deviceId=").nth(1).unwrap();
            let found = world.machines.iter().find(|(u, m)| u == user && listing(u, m)["deviceId"] == device);
            let m = &found.unwrap().1;
            let key = m.generate_one_time_keys(1).remove(0);
            m.mark_keys_as_published();
            (200, json!([{ "curve25519": m.identity_keys().curve25519, "oneTimeKey": { "key": key.key, "signature": key.signature } }]))
        }
        ("POST", p) if p.starts_with("/api/messages/") => {
            world.sent.push((p["/api/messages/".len()..].to_owned(), body));
            (201, json!({ "createdAt": "2026-12-27T10:00:00Z" }))
        }
        _ => (404, json!({ "error": "not_found" })),
    }
}

fn serve(stream: TcpStream, world: &Shared) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split(' ').map(str::to_owned);
    let (method, path) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    let mut length = 0;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header)?;
        if header.trim().is_empty() {
            break;
        }
        if let Some(n) = header.to_ascii_lowercase().strip_prefix("content-length:") {
            length = n.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let (status, reply) =
        answer(&mut world.lock().unwrap(), &method, &path, serde_json::from_slice(&body).unwrap_or(Value::Null));
    let text = if reply.is_null() { String::new() } else { reply.to_string() };
    let mut stream = stream;
    write!(stream, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len())
}

fn conversation(id: &str, kind: &str, peer: Option<&str>) -> Value {
    json!({ "id": id, "type": kind, "name": null, "otherUserId": peer, "otherUsername": peer.map(|_| "berk"), "memberCount": 2 })
}

fn world() -> (Client, Shared) {
    let store = Arc::new(Store::in_memory([7; 32]).unwrap());
    let world = Arc::new(Mutex::new(World {
        store: store.clone(),
        machines: vec![],
        own: Value::Null,
        own_keys: vec![],
        conversations: json!([conversation(SOHBET, "Dm", Some(BERK)), conversation(GRUP, "Group", None)]),
        pending: vec![],
        ignores_cursor: false,
        sent: vec![],
        created: SOHBET.into(),
        fallback_uploads: 0,
    }));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let shared = world.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let _ = serve(stream.unwrap(), &shared);
        }
    });
    let client = Client::new(&base, store).unwrap();
    client.login("ben", "x").unwrap();
    (client, world)
}

/// `user` hesabında, istemciyle oturumu açılmış yeni bir cihaz; rehbere eklenmez.
fn device(world: &Shared, user: &str) -> Arc<CryptoMachine> {
    let m = CryptoMachine::create(user.into());
    let mut w = world.lock().unwrap();
    let text = |v: &Value| v.as_str().unwrap().to_owned();
    m.update_directory(
        BEN.into(),
        vec![DirectoryDevice {
            curve25519: text(&w.own["curve25519"]),
            ed25519: text(&w.own["ed25519"]),
            signature: text(&w.own["signature"]),
            approved_by: None,
        }],
    );
    let key = w.own_keys.remove(0);
    let claimed = ClaimedKey { curve25519: text(&w.own["curve25519"]), key: text(&key["key"]), signature: text(&key["signature"]) };
    m.trust_device(BEN.into(), claimed.curve25519.clone()).unwrap();
    m.open_session(BEN.into(), claimed).unwrap();
    m
}

fn list(world: &Shared, user: &str, m: &Arc<CryptoMachine>) {
    world.lock().unwrap().machines.push((user.into(), m.clone()));
}

fn sealed(m: &CryptoMachine, conversation: &str, id: &str, kind: ItemKind, body: &str, at: i64) -> String {
    let item = Item { kind, conversation_id: conversation.into(), id: id.into(), body: body.into(), sent_at_ms: at };
    m.seal(BEN.into(), item, None).unwrap()
}

fn push(world: &Shared, sender: &str, conversation: &str, id: &str, content: String) {
    let mut w = world.lock().unwrap();
    let seq = w.pending.last().map_or(1, |p| p["seq"].as_i64().unwrap() + 1);
    w.pending.push(json!({ "seq": seq, "id": id, "conversationId": conversation, "senderId": sender, "content": content,
        "createdAt": "2026-12-27T10:00:00Z", "editedAt": null, "deletedAt": null, "unread": true }));
}

fn bodies(client: &Client, conversation: &str) -> Vec<String> {
    client.messages(conversation, None).unwrap().into_iter().map(|m| m.body).collect()
}

/// Bir grup üyesi, gruba birebir zarf yollayıp grubu ötekiler için kullanılmaz hâle getiremesin.
#[test]
fn gruba_konan_birebir_zarf_grubu_bozmaz() {
    let (client, world) = world();
    let berk = device(&world, BERK);
    list(&world, BERK, &berk);
    push(&world, BERK, GRUP, "m1", sealed(&berk, GRUP, "m1", ItemKind::Message, "tuzak", 1));
    push(&world, CEM, GRUP, "m2", "herkese merhaba".into());
    client.sync().unwrap();
    assert_eq!(bodies(&client, GRUP).last().unwrap(), "herkese merhaba");
    client.send(GRUP, "ben de buradayım").unwrap();
}

/// Rehberi artık bize kapalı bir kişinin mesajı, ardındaki mesajları tutmamalı.
#[test]
fn rehberi_kapanan_kisinin_mesaji_kuyrugu_durdurmaz() {
    let (client, world) = world();
    let (berk, cem) = (device(&world, BERK), device(&world, CEM));
    list(&world, BERK, &berk);
    push(&world, CEM, "ffffffff-0000-0000-0000-000000000006", "m1",
        sealed(&cem, "ffffffff-0000-0000-0000-000000000006", "m1", ItemKind::Message, "x", 1));
    push(&world, BERK, SOHBET, "m2", sealed(&berk, SOHBET, "m2", ItemKind::Message, "selam", 2));
    client.sync().unwrap();
    assert_eq!(bodies(&client, SOHBET), ["selam"]);
    // Açılamayan mesaj yok sayılmaz; kişi yeniden görünür olursa okunsun diye kuyrukta kalır.
    assert_eq!(world.lock().unwrap().pending.len(), 1);
}

/// Çevrimdışıyken çıkarıldığımız grubun bekleyen mesajı eşitlemeyi durdurmamalı.
#[test]
fn cikarildigimiz_grubun_mesaji_kuyrugu_durdurmaz() {
    let (client, world) = world();
    let berk = device(&world, BERK);
    list(&world, BERK, &berk);
    push(&world, CEM, "ffffffff-0000-0000-0000-000000000007", "m1", "eski grup".into());
    push(&world, BERK, SOHBET, "m2", sealed(&berk, SOHBET, "m2", ItemKind::Message, "selam", 2));
    client.sync().unwrap();
    assert_eq!(bodies(&client, SOHBET), ["selam"]);
}

/// Onay bekleyen bir sayfa dolusu mesaj, başka kişilerin mesajlarını geciktirmemeli.
#[test]
fn onay_bekleyenler_oteki_mesajlari_tutmaz() {
    let (client, world) = world();
    let (berk, cem, cem_yeni) = (device(&world, BERK), device(&world, CEM), device(&world, CEM));
    list(&world, BERK, &berk);
    list(&world, CEM, &cem);
    push(&world, CEM, "c", "m0", sealed(&cem, "c", "m0", ItemKind::Message, "x", 1));
    client.sync().unwrap();
    list(&world, CEM, &cem_yeni);
    for i in 0..500 {
        let id = format!("k{i}");
        push(&world, CEM, "c", &id, sealed(&cem_yeni, "c", &id, ItemKind::Message, "x", 1));
    }
    push(&world, BERK, SOHBET, "m1", sealed(&berk, SOHBET, "m1", ItemKind::Message, "selam", 2));
    let result = client.sync().unwrap();
    assert_eq!(result.blocked, [CEM]);
    assert_eq!(bodies(&client, SOHBET).last().unwrap(), "selam");
}

/// Sunucu istenen sayfa imlecini tanımasa da eşitleme sonsuz döngüye girmez.
#[test]
fn imleci_tanimayan_sunucuda_esitleme_biter() {
    let (client, world) = world();
    let (cem, cem_yeni) = (device(&world, CEM), device(&world, CEM));
    list(&world, CEM, &cem);
    push(&world, CEM, "c", "m0", sealed(&cem, "c", "m0", ItemKind::Message, "x", 1));
    client.sync().unwrap();
    list(&world, CEM, &cem_yeni);
    world.lock().unwrap().ignores_cursor = true;
    for i in 0..500 {
        let id = format!("k{i}");
        push(&world, CEM, "c", &id, sealed(&cem_yeni, "c", &id, ItemKind::Message, "x", 1));
    }
    assert_eq!(client.sync().unwrap().blocked, [CEM]);
}

/// En büyük boyda yüzlerce mesaj yollayan biri eşitlemeyi kilitleyememeli.
#[test]
fn buyuk_mesaj_yigini_esitlemeyi_kilitlemez() {
    let (client, world) = world();
    let berk = device(&world, BERK);
    list(&world, BERK, &berk);
    for i in 0..200 {
        push(&world, BERK, GRUP, &format!("b{i}"), "a".repeat(64_000));
    }
    push(&world, BERK, SOHBET, "m1", sealed(&berk, SOHBET, "m1", ItemKind::Message, "selam", 2));
    client.sync().unwrap();
    assert_eq!(bodies(&client, SOHBET), ["selam"]);
}

/// Sunucu yeni açılan birebir sohbeti grup gibi göstererek düz metin gönderttiremez.
#[test]
fn yeni_birebir_sohbet_grup_gosterilse_de_duz_gitmez() {
    let (client, world) = world();
    let berk = device(&world, BERK);
    list(&world, BERK, &berk);
    let yeni = "ffffffff-0000-0000-0000-000000000008";
    {
        let mut w = world.lock().unwrap();
        w.created = yeni.into();
        w.conversations = json!([conversation(yeni, "Group", None)]);
    }
    let id = client.open_direct(BERK).unwrap();
    let _ = client.send(&id, "gizli");
    assert!(!world.lock().unwrap().sent.iter().any(|(_, body)| body.to_string().contains("gizli")));
}

/// Sunucu, istenen kişinin yerine başkasıyla açılmış bir sohbet veremez.
#[test]
fn yeni_sohbetin_karsi_tarafi_degistirilemez() {
    let (client, world) = world();
    let cem = device(&world, CEM);
    list(&world, CEM, &cem);
    let yeni = "ffffffff-0000-0000-0000-000000000009";
    {
        let mut w = world.lock().unwrap();
        w.created = yeni.into();
        w.conversations = json!([conversation(yeni, "Dm", Some(CEM))]);
    }
    if let Ok(id) = client.open_direct(BERK) {
        assert!(client.send(&id, "berk'e özel").is_err());
    }
    assert!(world.lock().unwrap().sent.is_empty());
}

/// Bir sohbetin karşı tarafını değiştiren sunucu, öteki sohbetlerin listesini durduramaz.
#[test]
fn karsi_tarafi_degisen_sohbet_listeyi_durdurmaz() {
    let (client, world) = world();
    client.refresh_conversations().unwrap();
    let yeni = "ffffffff-0000-0000-0000-000000000010";
    world.lock().unwrap().conversations =
        json!([conversation(SOHBET, "Dm", Some(CEM)), conversation(yeni, "Group", None)]);
    client.refresh_conversations().unwrap();
    let shown = client.conversations().unwrap();
    assert!(shown.iter().any(|c| c.id == yeni));
    assert!(!shown.iter().any(|c| c.peer.as_deref() == Some(CEM)));
}

/// Düzenleme, mesajı gönderenin başka bir sohbetine taşıyamaz.
#[test]
fn duzenleme_mesaji_baska_sohbete_tasiyamaz() {
    let (client, world) = world();
    let berk = device(&world, BERK);
    list(&world, BERK, &berk);
    push(&world, BERK, SOHBET, "m1", sealed(&berk, SOHBET, "m1", ItemKind::Message, "ilk", 1_000));
    client.sync().unwrap();
    push(&world, BERK, GRUP, "m1", "grupta söylenmiş gibi".into());
    world.lock().unwrap().pending[0]["editedAt"] = json!("2026-12-27T11:00:00Z");
    client.sync().unwrap();
    assert_eq!(bodies(&client, SOHBET), ["ilk"]);
    assert!(bodies(&client, GRUP).is_empty());
}

/// Yedek anahtar haftada bir yenilenir; her açılışta değil.
#[test]
fn yedek_anahtar_haftada_bir_yenilenir() {
    let (client, world) = world();
    client.start().unwrap();
    assert_eq!(world.lock().unwrap().fallback_uploads, 1);
    let store = world.lock().unwrap().store.clone();
    store.put("fallback_at", &1_000).unwrap();
    client.start().unwrap();
    client.start().unwrap();
    assert_eq!(world.lock().unwrap().fallback_uploads, 2);
}
