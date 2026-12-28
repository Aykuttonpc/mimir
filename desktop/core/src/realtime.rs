//! Sunucunun "yeni bir şey var" kanalı (SignalR, JSON protokolü). İçerik buradan alınmaz;
//! olay yalnızca kuyruğun çekilmesini tetikler.

use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustls::pki_types::{pem::PemObject, CertificateDer};
use serde_json::{json, Value};
use tungstenite::client::IntoClientRequest;
use tungstenite::handshake::client::{Request, Response};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{client_tls_with_config, Connector, Message};

use crate::api::test_root;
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

type Socket = tungstenite::WebSocket<MaybeTlsStream<TcpStream>>;

fn connect(base: &str, request: Request) -> Result<(Socket, Response)> {
    // Derlemede birden çok altyapı varsa rustls kendisi seçemez ve çöker. Seçilmişse dokunulmaz.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let Some(root) = test_root(base) else {
        return tungstenite::connect(request).map_err(|_| Error::Network);
    };
    let mut roots = rustls::RootCertStore::empty();
    let root = CertificateDer::from_pem_slice(&root).map_err(|_| Error::Network)?;
    roots.add(root).map_err(|_| Error::Network)?;
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|_| Error::Network)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let address = request.uri().authority().ok_or(Error::Network)?.as_str();
    let stream = TcpStream::connect(address).map_err(|_| Error::Network)?;
    client_tls_with_config(request, stream, None, Some(Connector::Rustls(Arc::new(tls)))).map_err(|_| Error::Network)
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
    let (mut socket, _) = connect(base, request)?;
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
