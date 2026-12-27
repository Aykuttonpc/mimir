//! Düşmanca davranan sunucu ve kişilere karşı istemci sınamaları. Sunucu aynı süreçte
//! çalışan küçük bir taklittir: gerçek sunucunun vermeyeceği yanıtları da verebilir.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use mimir_client::{realtime, Client, Store};
use mimir_crypto::{ClaimedKey, CryptoMachine, DirectoryDevice, Item, ItemKind};
use proptest::prelude::*;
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
    /// Fotoğraf uçlarının yanıtı.
    photo: (u16, Value),
    store: Arc<Store>,
    /// Her yanıtın bir düğümünü bozar: (kaçıncı, yerine konacak değer).
    broken: Option<(usize, Value)>,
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
        (_, p) if p.starts_with("/api/photos/") => world.photo.clone(),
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
            let Some((_, m)) = found else { return (404, json!({ "error": "device_not_found" })) };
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

fn nodes(value: &Value) -> usize {
    1 + match value {
        Value::Array(list) => list.iter().map(nodes).sum(),
        Value::Object(map) => map.values().map(nodes).sum(),
        _ => 0,
    }
}

fn replace(value: &mut Value, left: &mut usize, with: &Value) -> bool {
    if *left == 0 {
        *value = with.clone();
        return true;
    }
    *left -= 1;
    match value {
        Value::Array(list) => list.iter_mut().any(|v| replace(v, left, with)),
        Value::Object(map) => map.values_mut().any(|v| replace(v, left, with)),
        _ => false,
    }
}

fn serve(stream: TcpStream, world: &Shared) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split(' ').map(str::to_owned);
    let (method, path) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    let (mut length, mut chunked) = (0, false);
    loop {
        let mut header = String::new();
        reader.read_line(&mut header)?;
        if header.trim().is_empty() {
            break;
        }
        if let Some(n) = header.to_ascii_lowercase().strip_prefix("content-length:") {
            length = n.trim().parse().unwrap();
        }
        chunked |= header.to_ascii_lowercase().starts_with("transfer-encoding: chunked");
    }
    // Gövdesiz istek de parçalı gelir; okunmadan kapatılan bağlantı sıfırlanır.
    if chunked {
        length = "0\r\n\r\n".len();
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let (status, reply) = {
        let mut world = world.lock().unwrap();
        let (status, mut reply) =
            answer(&mut world, &method, &path, serde_json::from_slice(&body).unwrap_or(Value::Null));
        if let Some((at, value)) = &world.broken {
            let mut left = at % nodes(&reply);
            replace(&mut reply, &mut left, value);
        }
        (status, reply)
    };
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
        photo: (503, Value::Null),
        broken: None,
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

/// Rastgele yanıt sınamasının bulduğu hata: kimlik başlığa yazılamayınca istemci bir daha bağlanamıyordu.
#[test]
fn bozuk_cihaz_kimligi_sonraki_istekleri_dusurmez() {
    let (client, world) = world();
    for id in ["®", "a\nb", ""] {
        world.lock().unwrap().broken = Some((1, id.into()));
        assert!(client.start().is_err());
        world.lock().unwrap().broken = None;
        client.start().unwrap();
    }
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

fn cases() -> u32 {
    std::env::var("PROPTEST_CASES").ok().and_then(|n| n.parse().ok()).unwrap_or(32)
}

fn any_json() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        any::<f64>().prop_map(Value::from),
        any::<String>().prop_map(Value::from),
        prop::sample::select(vec![BEN, BERK, CEM, SOHBET, GRUP, "Group", "Dm", "2026-12-27T10:00:00Z", "mimir-e2ee:2:{}"])
            .prop_map(Value::from),
    ];
    leaf.prop_recursive(3, 12, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::from),
            prop::collection::btree_map("[a-zA-Z]{1,8}", inner, 0..4)
                .prop_map(|m| Value::Object(m.into_iter().collect())),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, cases: cases(), ..ProptestConfig::default() })]

    /// Hangi yanıtın neresi bozulursa bozulsun: çökme yok, birebir sohbette sahte metin
    /// görünmez ve sunucu düzelince yazışma sürer.
    #[test]
    fn bozuk_yanit_istemciyi_bozmaz(rounds in prop::collection::vec((any::<usize>(), any_json()), 1..6)) {
        let (client, world) = world();
        client.start().unwrap();
        let berk = device(&world, BERK);
        list(&world, BERK, &berk);
        client.refresh_conversations().unwrap();
        let mut honest = vec![];
        for (i, broken) in rounds.into_iter().enumerate() {
            let (id, body) = (format!("m{i}"), format!("mesaj {i}"));
            push(&world, BERK, SOHBET, &id, sealed(&berk, SOHBET, &id, ItemKind::Message, &body, 1_000 + i as i64));
            honest.push(body);
            world.lock().unwrap().broken = Some(broken);
            let _ = client.start();
            let _ = client.refresh_conversations();
            let _ = client.sync();
            let _ = client.security(BERK);
            let _ = client.friends();
            let _ = client.send(SOHBET, "gizli");
            for shown in bodies(&client, SOHBET) {
                prop_assert!(shown.is_empty() || shown == "gizli" || honest.contains(&shown), "sahte metin: {shown}");
            }
        }
        world.lock().unwrap().broken = None;
        client.start().unwrap();
        client.refresh_conversations().unwrap();
        push(&world, BERK, SOHBET, "son", sealed(&berk, SOHBET, "son", ItemKind::Message, "geldi", 9_000));
        client.sync().unwrap();
        prop_assert!(bodies(&client, SOHBET).contains(&"geldi".to_owned()));
        prop_assert!(world.lock().unwrap().sent.iter().all(|(_, b)| !b.to_string().contains("gizli")));
    }

    #[test]
    fn bozuk_canli_olay_dinleyiciyi_cokertmez(frames in prop::collection::vec((any::<String>(), any_json()), 0..8)) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut socket = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            for (text, value) in frames {
                let event = json!({ "type": 1, "target": value, "arguments": value });
                for frame in [text, value.to_string(), event.to_string()] {
                    let _ = socket.send(tungstenite::Message::text(format!("{frame}\u{1e}")));
                }
            }
            let _ = socket.close(None);
            while socket.read().is_ok() {}
        });
        prop_assert!(realtime::listen(&base, "x", |_| true).is_err());
        server.join().unwrap();
    }
}

const FOTO: &[u8] = include_bytes!("../../../crypto/tests/veri/konumlu.jpg");

fn photo_note() -> String {
    let mut note = mimir_crypto::seal_photo(FOTO.to_vec()).unwrap().note;
    note.id = "99999999-0000-4000-8000-000000000001".into();
    mimir_crypto::photo_body(note).unwrap()
}

/// Yükleme düşünce fotoğraf cihazda kalır, yeniden denenince aynı kimlikle bir kez gider.
#[test]
fn yuklenemeyen_fotograf_yeniden_denenir() {
    let (client, world) = world();
    let id = client.add_photo(GRUP, FOTO.to_vec()).unwrap();
    let status = || client.messages(GRUP, None).unwrap().pop().unwrap().status;
    assert_eq!(status(), "sending");
    assert!(client.retry(&id).is_err());
    assert_eq!(status(), "failed");
    for (code, reply) in [(507, json!({ "error": "storage_full" })), (200, json!({ "id": "../../kimlik" })), (429, Value::Null)] {
        world.lock().unwrap().photo = (code, reply);
        assert!(client.retry(&id).is_err());
        assert_eq!(status(), "failed");
    }
    assert!(world.lock().unwrap().sent.is_empty(), "fotoğrafı yüklenmeyen mesaj gitmemeli");
    world.lock().unwrap().photo = (200, json!({ "id": "99999999-0000-4000-8000-000000000001" }));
    client.retry(&id).unwrap();
    assert_eq!(status(), "sent");
    let world = world.lock().unwrap();
    assert_eq!((world.sent.len(), world.sent[0].1["id"].as_str()), (1, Some(id.as_str())));
}

/// Yükleme sürerken kapanan uygulama açılınca mesaj sonsuza dek "gönderiliyor" kalmaz.
#[test]
fn yarim_kalan_yukleme_basarisiz_gorunur() {
    let (client, world) = world();
    client.add_photo(GRUP, FOTO.to_vec()).unwrap();
    let again = Client::new(client.base(), world.lock().unwrap().store.clone()).unwrap();
    assert_eq!(again.messages(GRUP, None).unwrap()[0].status, "failed");
}

/// Ulaşılamayan fotoğraf sunucuda bekler; bozuk ya da aşırı büyük olan bir kez denenip bırakılır.
#[test]
fn fotografin_alindisi_inince_verilir() {
    let (client, world) = world();
    push(&world, CEM, GRUP, "f1", photo_note());
    push(&world, CEM, GRUP, "m1", "ardındaki".into());
    assert_eq!(client.sync().unwrap().received, 2);
    assert_eq!(client.sync().unwrap().received, 0);
    let waiting = || world.lock().unwrap().pending.len();
    assert_eq!(waiting(), 1);
    assert!(client.fetch_photos().is_err());
    assert_eq!(waiting(), 1);
    world.lock().unwrap().photo = (200, "x".repeat(3_000_000).into());
    client.fetch_photos().unwrap();
    assert_eq!(waiting(), 0);
    assert!(matches!(client.photo("f1"), Err(mimir_client::Error::PhotoGone)));
}

/// İlk girişte sunucunun hesabımıza eklediği cihaz, biz onaylamadan yazdıklarımızı alamaz.
#[test]
fn ilk_giriste_gosterilen_kendi_cihazina_onaysiz_kopya_gitmez() {
    let (client, world) = world();
    let berk = device(&world, BERK);
    list(&world, BERK, &berk);
    let hayalet = CryptoMachine::create(BEN.into());
    list(&world, BEN, &hayalet);
    // Aynı hesap, yeni cihaz: rehberde baştan beri başka bir cihaz görünüyor.
    client.logout().unwrap();
    client.login("ben", "x").unwrap();
    client.send(SOHBET, "gizli").unwrap();
    let sent = world.lock().unwrap().sent[0].1["content"].as_str().unwrap().to_owned();
    assert!(sent.contains(&berk.identity_keys().curve25519));
    assert!(!sent.contains(&hayalet.identity_keys().curve25519));
}
