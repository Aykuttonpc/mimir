//! Pencere kabuğu olmadan arayüzü tarayıcıda dener. Yalnızca geliştirme içindir:
//! `desktop/e2e.sh --serve` sunucuyu ve iki kullanıcının penceresini birlikte açar.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use mimir_client::{background, commands, Client, Store};
use serde_json::{json, Value};

const PUBLIC: &str = "https://aykutonpc.com/mimir/";
const CONFIG: &str = include_str!("../../app/tauri.conf.json");

const BRIDGE: &str = r#"window.__TAURI__ = {
  core: { invoke: async (name, args) => {
    const response = await fetch('/' + name, { method: 'POST', body: JSON.stringify(args ?? {}) });
    if (response.headers.get('Content-Type').startsWith('application/octet-stream')) return response.arrayBuffer();
    const reply = await response.json();
    if (reply.error) throw reply.error;
    return reply.ok;
  } },
  event: { listen: async (_, handler) => {
    for (let after = 0; ;) {
      const updates = await (await fetch('/updates?' + after)).json();
      after += updates.length;
      updates.forEach((payload) => handler({ payload }));
      await new Promise((r) => setTimeout(r, 300));
    }
  } },
};
// Telefon kabuğu: /room.html#{"me":{"id":…},"id":…,"title":…,"pomodoro":true}
if (location.pathname === '/room.html') window.MimirNative = { post: async (text) => {
  const { id, command, args } = JSON.parse(text);
  if (command === 'ready') {
    Phone.open(JSON.parse(decodeURIComponent(location.hash.slice(1))));
    window.__TAURI__.event.listen('update', ({ payload }) => Phone.push(payload));
  } else if (id) {
    Phone.reply(id, await (await fetch('/call', { method: 'POST', body: JSON.stringify({ command, args }) })).json());
  }
} };"#;

pub type Updates = Mutex<Vec<Value>>;

/// Arama motorunun komutları ve sunucudan gelen haberler; bu kasa motoru tanımaz.
pub trait Extra: Send + Sync {
    fn answer(&self, name: &str, args: &Value) -> Option<(&'static str, Vec<u8>)>;
    fn on_update(&self, _: &background::Update) {}
}

struct Nothing;

impl Extra for Nothing {
    fn answer(&self, name: &str, args: &Value) -> Option<(&'static str, Vec<u8>)> {
        let quiet = name == "voice" && matches!(args["command"].as_str(), Some("state" | "show"));
        let reply = if quiet {
            json!({ "ok": null })
        } else {
            json!({ "error": { "message": "Önizlemede arama motoru yok." } })
        };
        Some(("application/json", reply.to_string().into_bytes()))
    }
}

#[allow(dead_code)]
fn main() {
    run(|_, _| Arc::new(Nothing));
}

fn server_url() -> String {
    std::env::var("MIMIR_TEST_URL").unwrap_or_else(|_| "http://127.0.0.1:5117/".into())
}

pub fn run(extra: impl FnOnce(&Arc<Client>, &Arc<Updates>) -> Arc<dyn Extra>) {
    let port = std::env::args().nth(1).unwrap_or_else(|| "5180".into());
    let server = server_url();
    let client =
        Arc::new(Client::new(&server, Arc::new(Store::in_memory([7; 32]).unwrap())).unwrap());
    if let (Ok(user), Ok(password)) = (
        std::env::var("MIMIR_PREVIEW_USER"),
        std::env::var("MIMIR_TEST_PASSWORD"),
    ) {
        client.login(&user, &password).unwrap();
    }
    let updates = Arc::new(Updates::default());
    let extra = extra(&client, &updates);
    {
        let (client, updates, extra) = (client.clone(), updates.clone(), extra.clone());
        std::thread::spawn(move || {
            background::run(&client, &AtomicBool::new(false), |u| {
                extra.on_update(&u);
                updates.lock().unwrap().push(json!(u));
            })
        });
    }
    println!("http://127.0.0.1:{port}");
    for stream in TcpListener::bind(format!("127.0.0.1:{port}"))
        .unwrap()
        .incoming()
        .flatten()
    {
        let (client, updates, extra) = (client.clone(), updates.clone(), extra.clone());
        std::thread::spawn(move || serve(stream, &client, &updates, &*extra));
    }
}

fn serve(
    mut stream: TcpStream,
    client: &Client,
    updates: &Updates,
    extra: &dyn Extra,
) -> Option<()> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let path = first.split(' ').nth(1)?.to_owned();
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        if line.trim().is_empty() {
            break;
        }
        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = v.trim().parse().ok()?;
        }
    }
    let ui = concat!(env!("CARGO_MANIFEST_DIR"), "/../app/ui");
    let (kind, body) = match path.split('?').next()? {
        "/call" => {
            let mut body = vec![0; length];
            reader.read_exact(&mut body).ok()?;
            let request: Value = serde_json::from_slice(&body).ok()?;
            let reply =
                match commands::dispatch(client, request["command"].as_str()?, &request["args"]) {
                    Ok(ok) => json!({ "ok": ok }),
                    Err(e) => json!({ "error": commands::error_json(&e) }),
                };
            ("application/json", reply.to_string().into_bytes())
        }
        "/updates" => {
            let after: usize = path.split('?').nth(1)?.parse().ok()?;
            let all = updates.lock().unwrap();
            (
                "application/json",
                json!(all.get(after..).unwrap_or_default())
                    .to_string()
                    .into_bytes(),
            )
        }
        name @ ("/voice" | "/frame" | "/fullscreen") => {
            let mut body = vec![0; length];
            reader.read_exact(&mut body).ok()?;
            extra.answer(&name[1..], &serde_json::from_slice(&body).ok()?)?
        }
        "/bridge.js" => ("text/javascript", BRIDGE.into()),
        name if name.ends_with(".css") => ("text/css", std::fs::read(format!("{ui}{name}")).ok()?),
        name if name.ends_with(".js") => (
            "text/javascript",
            std::fs::read(format!("{ui}{name}")).ok()?,
        ),
        name if name.ends_with(".webp") => {
            ("image/webp", std::fs::read(format!("{ui}{name}")).ok()?)
        }
        name if name.ends_with(".glb") => (
            "model/gltf-binary",
            std::fs::read(format!("{ui}{name}")).ok()?,
        ),
        name => {
            let name = if name == "/room.html" {
                name
            } else {
                "/index.html"
            };
            let page = std::fs::read_to_string(format!("{ui}{name}")).ok()?;
            (
                "text/html",
                page.replace(PUBLIC, &server_url())
                    .replace(
                        "<script src=\"dom.js\">",
                        "<script src=\"bridge.js\"></script><script src=\"dom.js\">",
                    )
                    .into_bytes(),
            )
        }
    };
    // Penceredeki kısıtlar burada da geçerli olsun; telefon sayfası kendininkini taşır.
    let config: Value = serde_json::from_str(CONFIG).ok()?;
    let policy = match kind {
        "text/html" if !path.starts_with("/room.html") => {
            format!(
                "Content-Security-Policy: {}\r\n",
                config["app"]["security"]["csp"].as_str()?.replace(
                    PUBLIC.trim_end_matches("/mimir/"),
                    server_url().trim_end_matches('/')
                )
            )
        }
        _ => String::new(),
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}; charset=utf-8\r\n{policy}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .ok()?;
    stream.write_all(&body).ok()
}
