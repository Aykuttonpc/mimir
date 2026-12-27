//! Android'in kullandığı yol: ortak `GroupEngine`, kendi ağı ve deposuyla, PC çekirdeğiyle aynı
//! grupta konuşur. `desktop/e2e.sh` çalıştırır.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use mimir_client::{Client, Error, Store};
use mimir_crypto::group_flow::{is_group_envelope, FlowError, GroupEngine, GroupHost, GroupNotice, GroupPost};
use mimir_crypto::{body_kind, BodyKind, CryptoMachine, DirectoryDevice, GroupMachine, Item, ItemKind, StatePart};
use serde_json::{json, Value};

const KEY: [u8; 32] = [9; 32];
const PHOTO: &[u8] = include_bytes!("../../../crypto/tests/veri/konumlu.jpg");

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} yok; desktop/e2e.sh ile çalıştır"))
}

fn person(name: &str) -> Client {
    let client = Client::new(&env("MIMIR_TEST_URL"), Arc::new(Store::in_memory([7; 32]).unwrap())).unwrap();
    // Giriş uçları dakikada on denemeyle sınırlı.
    for _ in 0..8 {
        match client.login(name, &env("MIMIR_TEST_PASSWORD")) {
            Err(Error::Refused(429, _)) => std::thread::sleep(Duration::from_secs(10)),
            other => {
                let me = other.unwrap().id;
                // Başka sınamadan kalan cihaz onay bekler ve şifrelemeyi açtırmazdı.
                for old in client.security(&me).unwrap().devices.iter().filter(|d| !d.this_device) {
                    client.remove_own_device(&old.device_id).unwrap();
                }
                return client;
            }
        }
    }
    panic!("{name} giriş yapamadı");
}

type Flow<T> = Result<T, FlowError>;

/// Uygulamanın diske yazdıkları; yeniden açılışta yalnızca bunlar kalır.
#[derive(Default)]
struct Disk {
    machine: String,
    groups: HashMap<String, String>,
    names: HashMap<String, String>,
    /// kimlik → (gönderen, metin); açılamayan mesajda metin yok.
    messages: Vec<(String, String, Option<String>)>,
    notices: Vec<String>,
}

struct Phone {
    token: String,
    device: Mutex<String>,
    user: String,
    machine: Arc<CryptoMachine>,
    disk: Arc<Mutex<Disk>>,
    engine: OnceLock<Weak<GroupEngine>>,
}

impl Phone {
    fn http(&self, method: &str, path: &str, body: Option<String>) -> Flow<Value> {
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        let request = ureq::http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", env("MIMIR_TEST_URL")))
            .header("Authorization", format!("Bearer {}", self.token))
            .header("X-App-Version", "9.9.9")
            .header("X-Device-Id", self.device.lock().unwrap().as_str())
            .header("Content-Type", "application/json");
        let mut reply = match body {
            Some(body) => agent.run(request.body(body).unwrap()),
            None => agent.run(request.body(()).unwrap()),
        }
        .map_err(|_| FlowError::Network)?;
        let status = reply.status().as_u16();
        let body: Value = serde_json::from_str(&reply.body_mut().read_to_string().unwrap()).unwrap_or(Value::Null);
        if (200..300).contains(&status) {
            return Ok(body);
        }
        Err(FlowError::Refused { status, code: body["error"].as_str().unwrap_or_default().into() })
    }

    fn engine(&self) -> Arc<GroupEngine> {
        self.engine.get().unwrap().upgrade().unwrap()
    }
}

impl GroupHost for Phone {
    fn request(&self, method: String, path: String, body: Option<String>) -> Flow<String> {
        self.http(&method, &path, body).map(|v| v.to_string())
    }

    fn save(&self, parts: Vec<StatePart>) -> Flow<()> {
        let mut disk = self.disk.lock().unwrap();
        for part in parts {
            match part.value {
                Some(value) => disk.groups.insert(part.name, value),
                None => disk.groups.remove(&part.name),
            };
        }
        Ok(())
    }

    fn refresh_directory(&self, user: String, _force: bool) -> Flow<()> {
        let listed = self.http("GET", &format!("api/keys/users/{user}/devices"), None)?;
        let text = |v: &Value| v.as_str().unwrap().to_owned();
        let devices = listed.as_array().unwrap().iter().map(|d| DirectoryDevice {
            curve25519: text(&d["curve25519"]),
            ed25519: text(&d["ed25519"]),
            signature: text(&d["signature"]),
            approved_by: None,
        });
        self.machine.update_directory(user, devices.collect());
        self.disk.lock().unwrap().machine = self.machine.export_state(KEY.to_vec()).unwrap();
        Ok(())
    }

    // Akış `sync` içindeyken aynı motora geri girilir; Android'de de böyledir.
    fn drain(&self) -> Flow<()> {
        let mut after = 0;
        loop {
            let page = self.http("GET", &format!("api/messages/pending?limit=200&after={after}"), None)?;
            let rows: Vec<_> = page.as_array().unwrap().iter().filter(|r| r["seq"].as_i64().unwrap() > after).cloned().collect();
            if rows.is_empty() {
                return Ok(());
            }
            let mut done = Vec::new();
            for row in &rows {
                let seq = row["seq"].as_i64().unwrap();
                after = after.max(seq);
                let text = |name: &str| row[name].as_str().unwrap_or_default().to_owned();
                let content = text("content");
                let body = if !row["deletedAt"].is_null() {
                    self.disk.lock().unwrap().messages.retain(|m| m.0 != text("id"));
                    done.push(seq);
                    continue;
                } else if is_group_envelope(&content) {
                    match self.engine().open(text("senderId"), text("conversationId"), text("id"), content) {
                        Ok(item) => Some(item.body),
                        Err(FlowError::NeedsApproval) => continue,
                        Err(FlowError::Group { .. }) => None,
                        Err(e) => return Err(e),
                    }
                } else {
                    Some(content)
                };
                let mut disk = self.disk.lock().unwrap();
                disk.messages.retain(|m| m.0 != text("id"));
                disk.messages.push((text("id"), text("senderId"), body));
                done.push(seq);
            }
            self.engine().save()?;
            self.http("POST", "api/messages/ack", Some(json!({ "seqs": done }).to_string()))?;
        }
    }

    fn refresh_conversations(&self) -> Flow<()> {
        Ok(())
    }

    fn names(&self) -> Flow<HashMap<String, String>> {
        Ok(self.disk.lock().unwrap().names.clone())
    }

    fn remember_names(&self, names: HashMap<String, String>) -> Flow<()> {
        self.disk.lock().unwrap().names = names;
        Ok(())
    }

    fn note(&self, notice: GroupNotice) -> Flow<()> {
        self.disk.lock().unwrap().notices.push(notice.body);
        Ok(())
    }
}

struct Post {
    phone: Arc<Phone>,
    method: &'static str,
    path: String,
    body: Value,
}

impl GroupPost for Post {
    fn post(&self, content: String) -> Flow<String> {
        let mut body = self.body.clone();
        body["content"] = content.into();
        self.phone.http(self.method, &self.path, Some(body.to_string())).map(|v| v.to_string())
    }
}

struct App {
    phone: Arc<Phone>,
    engine: Arc<GroupEngine>,
}

impl App {
    fn open(token: String, user: String, disk: Arc<Mutex<Disk>>) -> Self {
        let (machine, groups) = {
            let mut disk = disk.lock().unwrap();
            if disk.machine.is_empty() {
                disk.machine = CryptoMachine::create(user.clone()).export_state(KEY.to_vec()).unwrap();
            }
            let machine = CryptoMachine::restore(disk.machine.clone(), KEY.to_vec()).unwrap();
            let parts = disk.groups.iter().map(|(n, v)| StatePart { name: n.clone(), value: Some(v.clone()) }).collect();
            let groups = GroupMachine::restore(machine.clone(), parts, KEY.to_vec()).unwrap();
            (machine, groups)
        };
        let phone = Arc::new(Phone {
            token,
            device: Mutex::default(),
            user,
            machine: machine.clone(),
            disk,
            engine: OnceLock::new(),
        });
        let engine = GroupEngine::new(machine.clone(), groups, KEY.to_vec(), phone.clone());
        phone.engine.set(Arc::downgrade(&engine)).unwrap();
        let keys = machine.identity_keys();
        let body = json!({ "curve25519": keys.curve25519, "ed25519": keys.ed25519, "label": "cihaz-ortak",
            "signature": machine.registration_signature() });
        let own = phone.http("POST", "api/keys/devices", Some(body.to_string())).unwrap();
        *phone.device.lock().unwrap() = own["deviceId"].as_str().unwrap().into();
        phone.refresh_directory(phone.user.clone(), true).unwrap();
        engine.publish_key_packages().unwrap();
        Self { phone, engine }
    }

    fn login(name: &str) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        let body = json!({ "usernameOrEmail": name, "password": env("MIMIR_TEST_PASSWORD") }).to_string();
        for _ in 0..8 {
            let request = ureq::http::Request::post(format!("{}api/auth/login", env("MIMIR_TEST_URL")))
                .header("X-App-Version", "9.9.9")
                .header("Content-Type", "application/json");
            let mut reply = agent.run(request.body(body.clone()).unwrap()).unwrap();
            if reply.status() == 429 {
                std::thread::sleep(Duration::from_secs(10));
                continue;
            }
            assert_eq!(reply.status(), 200);
            let tokens: Value = serde_json::from_str(&reply.body_mut().read_to_string().unwrap()).unwrap();
            let token = tokens["accessToken"].as_str().unwrap().to_owned();
            return Self::open(token.clone(), whoami(&token), Arc::default());
        }
        panic!("{name} giriş yapamadı");
    }

    /// Uygulama kapanıp açılır: bellektekiler gider, disk kalır.
    fn reopen(self) -> Self {
        Self::open(self.phone.token.clone(), self.phone.user.clone(), self.phone.disk.clone())
    }

    fn put(&self, kind: ItemKind, chat: &str, id: &str, text: &str) -> Flow<String> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let item = Item { kind, conversation_id: chat.into(), id: id.into(), body: text.into(), sent_at_ms: now };
        let (method, path, body) = match kind {
            ItemKind::Edit => ("PATCH", format!("api/messages/{id}"), json!({ "conversationId": chat })),
            _ => ("POST", format!("api/messages/{chat}"), json!({ "id": id })),
        };
        self.engine.send(item, Arc::new(Post { phone: self.phone.clone(), method, path, body }))
    }

    fn send(&self, chat: &str, text: &str) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        self.put(ItemKind::Message, chat, &id, text).unwrap();
        id
    }

    fn bodies(&self) -> Vec<String> {
        self.engine.sync().unwrap();
        self.phone.disk.lock().unwrap().messages.iter().map(|m| m.2.clone().unwrap_or("?".into())).collect()
    }

    fn notices(&self) -> String {
        self.phone.disk.lock().unwrap().notices.join("\n")
    }
}

fn whoami(token: &str) -> String {
    let agent: ureq::Agent = ureq::Agent::new_with_defaults();
    let request = ureq::http::Request::get(format!("{}api/me", env("MIMIR_TEST_URL")))
        .header("X-App-Version", "9.9.9")
        .header("Authorization", format!("Bearer {token}"));
    let mut reply = agent.run(request.body(()).unwrap()).unwrap();
    let me: Value = serde_json::from_str(&reply.body_mut().read_to_string().unwrap()).unwrap();
    me["id"].as_str().unwrap().to_owned()
}

fn read(client: &Client, chat: &str) -> Vec<String> {
    client.sync().unwrap();
    let all = client.messages(chat, None).unwrap().into_iter();
    all.filter(|m| m.status != "notice").map(|m| if m.status == "unreadable" { "?".into() } else { m.body }).collect()
}

fn ends(seen: Vec<String>, last: &[&str]) {
    assert!(seen.ends_with(&last.iter().map(|s| s.to_string()).collect::<Vec<_>>()), "{seen:?}");
}

#[test]
#[ignore = "çalışan bir sunucu ister"]
fn android_yolu_pc_ile_ayni_grupta_konusur() {
    let (pelin, rana) = (person("pelin"), person("rana"));
    let selim = App::login("selim");
    let (rana_id, selim_id) = (rana.me().unwrap().id, selim.phone.user.clone());
    // Şifrelemeden habersiz eski istemcinin kurduğu düz grup
    let agent: ureq::Agent = ureq::Agent::config_builder().build().into();
    let made: Value = agent
        .post(format!("{}api/conversations", env("MIMIR_TEST_URL")))
        .header("Authorization", format!("Bearer {}", pelin.access_token().unwrap()))
        .header("X-App-Version", "9.9.9")
        .send_json(json!({ "type": "Group", "name": "Karışık", "memberIds": [rana_id, selim_id] }))
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    let chat = made["id"].as_str().unwrap().to_owned();
    pelin.refresh_conversations().unwrap();
    pelin.send(&chat, "düz").unwrap();

    // PC çevirir, telefon davetle girer
    pelin.encrypt_group(&chat).unwrap();
    pelin.send(&chat, "bir").unwrap();
    assert_eq!(selim.bodies(), ["düz", "bir"]);
    assert!(selim.engine.is_encrypted(chat.clone()) && selim.engine.security(chat.clone()).unwrap().joined);
    assert!(selim.notices().contains("Önceki mesajlar şifresiz gönderildi"), "{}", selim.notices());
    let written = selim.send(&chat, "telefondan 👋");
    ends(read(&pelin, &chat), &["bir", "telefondan 👋"]);
    ends(read(&rana, &chat), &["bir", "telefondan 👋"]);
    selim.put(ItemKind::Edit, &chat, &written, "düzeltildi").unwrap();
    ends(read(&pelin, &chat), &["düzeltildi"]);

    // Fotoğrafın anahtarı sunucuya açık gitmez; iki yol da aynı tanımı okur
    let photo = pelin.add_photo(&chat, PHOTO.to_vec()).unwrap();
    pelin.retry(&photo).unwrap();
    let pending = selim.phone.http("GET", "api/messages/pending?limit=200&after=0", None).unwrap();
    let row = pending.as_array().unwrap().iter().find(|r| r["id"] == photo.as_str()).unwrap();
    let wire = row["content"].as_str().unwrap();
    assert!(is_group_envelope(wire) && !wire.contains("mimir-foto"));
    selim.engine.sync().unwrap();
    let body = selim.phone.disk.lock().unwrap().messages.last().unwrap().2.clone().unwrap();
    assert!(matches!(body_kind(body), BodyKind::Photo { .. }));
    rana.sync().unwrap();
    rana.fetch_photos().unwrap();
    assert_eq!(rana.photo(&photo).unwrap(), pelin.photo(&photo).unwrap());

    // Telefon kapanıp açılır, arada anahtar yenilenir
    let selim = selim.reopen();
    pelin.remove_member(&chat, &rana_id).unwrap();
    pelin.send(&chat, "rana yok").unwrap();
    ends(selim.bodies(), &["rana yok"]);
    let before = read(&rana, &chat);
    assert!(!before.iter().any(|b| b == "rana yok"), "{before:?}");
    selim.send(&chat, "ikimiz");
    ends(read(&pelin, &chat), &["rana yok", "ikimiz"]);

    // Telefonun kurduğu grup: üye ekler, çıkarır, baştan kurar
    let own = selim.engine.create("Telefonun".into(), vec![pelin.me().unwrap().id], false).unwrap();
    pelin.refresh_conversations().unwrap();
    assert_eq!(selim.engine.security(own.clone()).unwrap().text, "Mesajlar uçtan uca şifreli.");
    selim.send(&own, "kurdum");
    ends(read(&pelin, &own), &["kurdum"]);
    selim.engine.add_members(own.clone(), vec![rana_id.clone()]).unwrap();
    selim.send(&own, "rana geldi");
    assert_eq!(read(&rana, &own), ["rana geldi"], "eklenen öncekini okuyamaz");
    rana.send(&own, "selam").unwrap();
    ends(selim.bodies(), &["selam"]);
    selim.engine.remove_member(own.clone(), rana_id.clone()).unwrap();
    selim.send(&own, "rana gitti");
    ends(read(&pelin, &own), &["selam", "rana gitti"]);
    assert_eq!(read(&rana, &own).iter().filter(|b| *b == "rana gitti").count(), 0);
    selim.engine.reset(own.clone()).unwrap();
    selim.send(&own, "baştan");
    ends(read(&pelin, &own), &["baştan"]);
    pelin.send(&own, "tamam").unwrap();
    ends(selim.bodies(), &["tamam"]);

    // Ayrılan telefon sonrasını alamaz, kalan yazmayı sürdürür
    selim.engine.leave(chat.clone()).unwrap();
    pelin.sync().unwrap();
    pelin.send(&chat, "tek kaldım").unwrap();
    assert!(!selim.bodies().contains(&"tek kaldım".to_string()));
}
