//! Sunucunun "yeni bir şey var" kanalı (SignalR, JSON protokolü). İçerik buradan alınmaz;
//! olay yalnızca kuyruğun çekilmesini tetikler.

use std::net::TcpStream;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::Message;

use crate::{Error, Result};

const END: char = '\u{1e}';
const PING_EVERY: Duration = Duration::from_secs(15);
const SILENCE_LIMIT: Duration = Duration::from_secs(45);
/// Giden "yazıyor" haberi en çok bu kadar bekler.
const READ_WAIT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Connected,
    /// Sessizlik; dinleyen vazgeçmek isterse burada fırsat bulur.
    Idle,
    /// Sunucu yönteminin adı ve ilk değişkeni.
    Server(String, Value),
}

/// Bağlantı kopana ya da `on_event` false dönene kadar çalışır.
pub fn listen(base: &str, token: &str, on_event: impl FnMut(Event) -> bool) -> Result<()> {
    talk(base, token, Vec::new, on_event)
}

/// `listen` gibi; ayrıca `outgoing`in verdiği sunucu çağrılarını (yöntem, değişkenler) yanıt beklemeden yollar.
pub fn talk(
    base: &str,
    token: &str,
    mut outgoing: impl FnMut() -> Vec<(&'static str, Value)>,
    mut on_event: impl FnMut(Event) -> bool,
) -> Result<()> {
    let url = format!("{}hubs/dm", base.replacen("http", "ws", 1));
    let mut request = url.into_client_request().map_err(|_| Error::Network)?;
    // Anahtar adreste değil başlıkta: adresler ara sunucuların günlüğüne düşebilir.
    let bearer = format!("Bearer {token}").parse().map_err(|_| Error::Network)?;
    request.headers_mut().insert("Authorization", bearer);
    // Derlemede birden çok altyapı varsa rustls kendisi seçemez ve çöker. Seçilmişse dokunulmaz.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let (mut socket, _) = tungstenite::connect(request).map_err(|_| Error::Network)?;
    match socket.get_ref() {
        MaybeTlsStream::Plain(s) => set_timeout(s),
        MaybeTlsStream::Rustls(s) => set_timeout(s.get_ref()),
        _ => {}
    }

    socket
        .send(Message::text(format!("{{\"protocol\":\"json\",\"version\":1}}{END}")))
        .map_err(|_| Error::Network)?;

    let mut ready = false;
    let mut last_ping = Instant::now();
    let mut last_heard = Instant::now();
    loop {
        if last_ping.elapsed() > PING_EVERY {
            socket.send(Message::text(format!("{{\"type\":6}}{END}"))).map_err(|_| Error::Network)?;
            last_ping = Instant::now();
        }
        if ready {
            for (target, arguments) in outgoing() {
                let call = json!({ "type": 1, "target": target, "arguments": arguments });
                socket.send(Message::text(format!("{call}{END}"))).map_err(|_| Error::Network)?;
            }
        }
        if last_heard.elapsed() > SILENCE_LIMIT {
            return Err(Error::Network);
        }
        let text = match socket.read() {
            Ok(Message::Text(text)) => text,
            Ok(Message::Close(_)) => return Err(Error::Network),
            Ok(_) => continue,
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) =>
            {
                if !on_event(Event::Idle) {
                    let _ = socket.close(None);
                    return Ok(());
                }
                continue;
            }
            Err(_) => return Err(Error::Network),
        };
        last_heard = Instant::now();
        for frame in text.split(END).filter(|f| !f.is_empty()) {
            let Ok(value) = serde_json::from_str::<Value>(frame) else { continue };
            let event = if !ready {
                if !value["error"].is_null() {
                    return Err(Error::Network);
                }
                ready = true;
                Event::Connected
            } else if value["type"] == 1 {
                Event::Server(
                    value["target"].as_str().unwrap_or_default().to_owned(),
                    value["arguments"][0].clone(),
                )
            } else if value["type"] == 7 {
                return Err(Error::Network);
            } else {
                continue;
            };
            if !on_event(event) {
                let _ = socket.close(None);
                return Ok(());
            }
        }
    }
}

fn set_timeout(stream: &TcpStream) {
    let _ = stream.set_read_timeout(Some(READ_WAIT));
}
