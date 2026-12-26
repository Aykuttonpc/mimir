//! Mesaj kaydı diskte şifreli durur; anahtarı işletim sisteminin parola kasasındadır.

use std::path::PathBuf;

use keyring::Entry;
use mimir_client::Store;
use tauri::{AppHandle, Manager};

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    }
    Ok(dir.join("mimir.db"))
}

fn entry() -> Result<Entry, String> {
    Entry::new("com.aykutcincik.mimir", "yerel-kayit").map_err(no_vault)
}

fn no_vault(e: keyring::Error) -> String {
    format!("Bilgisayarın parola kasasına ulaşılamadı. Linux'ta GNOME Keyring ya da KWallet açık olmalı. ({e})")
}

// KWallet metin olmayan sırrı reddediyor; anahtar bu yüzden onaltılık yazılır.
fn to_hex(key: &[u8; 32]) -> String {
    key.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut key = [0; 32];
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(key)
}

pub fn open(app: &AppHandle) -> Result<Store, String> {
    let path = file(app)?;
    let entry = entry()?;
    let saved = match entry.get_password() {
        Ok(text) => from_hex(&text),
        Err(keyring::Error::NoEntry) => None,
        Err(e) if path.exists() => return Err(no_vault(e)),
        Err(keyring::Error::BadEncoding(_)) => None,
        Err(e) => return Err(no_vault(e)),
    };
    let key = match saved {
        Some(key) => key,
        // Eski kaydın üstüne yeni anahtarla yazmak onu sessizce kullanılmaz ederdi.
        None if path.exists() => {
            return Err("Mesajların anahtarı parola kasasında bulunamadı. Kasa silinmişse eski mesajlar açılamaz.".into())
        }
        None => {
            let mut key = [0; 32];
            getrandom::fill(&mut key).map_err(|e| e.to_string())?;
            entry.set_password(&to_hex(&key)).map_err(no_vault)?;
            key
        }
    };
    Store::open(&path, key).map_err(|e| e.to_string())
}

pub fn erase(app: &AppHandle) -> Result<(), String> {
    let path = file(app)?;
    for suffix in ["", "-wal", "-shm"] {
        let mut name = path.clone().into_os_string();
        name.push(suffix);
        match std::fs::remove_file(&name) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => {}
        }
    }
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(no_vault(e)),
    }
}
