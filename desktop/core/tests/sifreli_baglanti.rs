//! Diğer testler şifresiz yerel sunucuya bağlanır; bu dosya canlıdaki `https` yolunu dener.

use std::io::Read;
use std::net::TcpListener;

use mimir_client::realtime::listen;

#[test]
fn https_adresinde_cokmeden_el_sikisir() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("https://{}/", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let mut first = [0u8; 1];
        listener.accept().unwrap().0.read_exact(&mut first).unwrap();
        first[0]
    });
    // Karşı taraf yanıt vermeden kapatır: beklenen, çökme değil bağlantı hatası.
    assert!(listen(&base, "anahtar", |_| true).is_err());
    assert_eq!(server.join().unwrap(), 0x16, "TLS el sıkışması başlamalı");
}
