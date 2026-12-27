//! İmzalı güncelleme: paketi hangi sunucu verirse versin, yayın anahtarıyla imzalanmamışsa kurulmaz.

use serde_json::{json, Value};
use tauri::{AppHandle, Runtime};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

pub async fn install<R: Runtime>(app: AppHandle<R>) -> Result<(), Value> {
    let (update, package) = fetch(&app).await.map_err(|e| described(&e))?;
    // Paket yöneticisi parola sorabilir; pencere o sırada donmasın.
    tauri::async_runtime::spawn_blocking(move || update.install(package))
        .await
        .map_err(|e| json!({ "code": "other", "message": e.to_string() }))?
        .map_err(|e| described(&e))?;
    app.request_restart();
    Ok(())
}

/// İmzası ve imzadaki sürüm numarası doğrulanmış paketi verir.
async fn fetch<R: Runtime>(app: &AppHandle<R>) -> Result<(Update, Vec<u8>), Error> {
    let update = app.updater()?.check().await?.ok_or(Error::ReleaseNotFound)?;
    let package = update.download(|_, _| {}, || {}).await?;
    Ok((update, package))
}

fn forged(error: &Error) -> bool {
    matches!(
        error,
        Error::Minisign(_)
            | Error::Base64(_)
            | Error::SignatureUtf8(_)
            | Error::SignedVersionMismatch { .. }
            | Error::MissingSignedVersion
    )
}

fn described(error: &Error) -> Value {
    if forged(error) {
        return json!({ "code": "forged", "message": "Güncelleme paketinin imzası doğrulanamadı, kurulmadı. Sunucu ele geçirilmiş olabilir; başka yerden de indirme, sunucuyu işletene haber ver." });
    }
    let message = match error {
        Error::AuthenticationFailed => "Kurulum için gereken izin verilmedi.".to_owned(),
        Error::ReleaseNotFound => "Sunucuda kurulacak yeni bir sürüm bulunamadı.".to_owned(),
        other => format!("Güncelleme kurulamadı: {other}"),
    };
    json!({ "code": "other", "message": message })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use tauri::test::{mock_builder, mock_context, noop_assets};

    // Yalnız bu sınama için üretilip özel yarısı silinmiş anahtarlar; ikisi de 0.2.0 diye imzaladı.
    const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IERGMUY5QzdBNzlCOEFBMDgKUldRSXFyaDVlcHdmMzljbEJNb3c4dVl1OG5JSlJUdG12Ti8vbFpGNzVkQklaV01zM010Nm5sbzIK";
    const SIGNED: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRSXFyaDVlcHdmMzZRUGEvbkxvTUJuTFhUcHpDN3dvN1hQYXRoSlhGN1Erc2NNcVhlUnRMcnFQMXZBVk1WdUQ5OVR2UFN4RmlyTzlXQ1JxWG1ISTVzd1lVU0pNa3ZWb2dNPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4Mzg4MTYzCWZpbGU6eWVuaQl2ZXJzaW9uOjAuMi4wCjQzcHlvVVE3VXhqQ3V6NERoVGxqdGZZaUErLy9kdEZBcE11SnE1UldyaVZrbFI1bUttS015VTZzSXY4VE5GTVU3cUJFQ1FCQ0RTN01rRVNnY29oK0NRPT0K";
    const FOREIGN: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUcER0dlAzUHlFNEtETzBIN0VFQlU2ZkEzbm5KdVp2VzltNkE3cE5PR3NLY3FaOGZIU2ZQOUVMSjVnaEFUNHR5RGlnUy8zQ2tzWk5pY3FIZlIyckI1aTk2N2ZGUk5wT0FVPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4Mzg4MTY0CWZpbGU6c2FodGUJdmVyc2lvbjowLjIuMAp4bnBOYU00WmkwcGI4U3I0YnZuOU1jSS9KblNnVDRDbDAzYzdWNWtTSXJwekVaeUo3QXAyNENwc3NVSUZLdk1vTEtGZmxvZzVDTHIvSHFZa2UwSzFCUT09Cg==";
    const PACKAGE: &[u8] = b"\x7fELFyeni";

    fn outcome(announced: &str, signature: &str, package: &'static [u8]) -> Result<Vec<u8>, Error> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let manifest = json!({ "version": announced, "platforms": {
            tauri_plugin_updater::target().unwrap(): { "url": format!("{address}/paket"), "signature": signature },
        }})
        .to_string();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut request = [0; 4096];
                let read = stream.read(&mut request).unwrap_or(0);
                let body = if request[..read].starts_with(b"GET /paket") { package } else { manifest.as_bytes() };
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&[head.as_bytes(), body].concat());
            }
        });

        let mut context = mock_context(noop_assets());
        context.config_mut().plugins.0.insert(
            "updater".to_owned(),
            json!({
                "pubkey": KEY, "endpoints": [address], "requireSignedVersion": true,
                "dangerousInsecureTransportProtocol": true,
            }),
        );
        let app = mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap();
        tauri::async_runtime::block_on(fetch(app.handle())).map(|(_, package)| package)
    }

    #[test]
    fn yalniz_yayin_anahtariyla_imzali_paket_kabul_edilir() {
        assert_eq!(outcome("0.2.0", SIGNED, PACKAGE).unwrap(), PACKAGE);
        for (case, result) in [
            ("başka anahtar", outcome("0.2.0", FOREIGN, PACKAGE)),
            ("değişmiş paket", outcome("0.2.0", SIGNED, b"\x7fELFkotu")),
            ("eski paket, yeni numara", outcome("0.3.0", SIGNED, PACKAGE)),
            ("imzasız", outcome("0.2.0", "", PACKAGE)),
        ] {
            assert!(forged(&result.unwrap_err()), "{case}");
        }
        assert!(matches!(outcome("0.0.1", SIGNED, PACKAGE), Err(Error::ReleaseNotFound)));
    }
}
