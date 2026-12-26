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

pub fn open(app: &AppHandle) -> Result<Store, String> {
    let path = file(app)?;
    let entry = entry()?;
    let key: [u8; 32] = match entry.get_secret() {
        Ok(secret) => secret.try_into().map_err(|_| "Kasadaki anahtar bozuk.".to_owned())?,
        // Eski kaydın üstüne yeni anahtarla yazmak onu sessizce kullanılmaz ederdi.
        Err(keyring::Error::NoEntry) if path.exists() => {
            return Err("Mesajların anahtarı parola kasasında bulunamadı. Kasa silinmişse eski mesajlar açılamaz.".into())
        }
        Err(keyring::Error::NoEntry) => {
            let mut key = [0; 32];
            getrandom::fill(&mut key).map_err(|e| e.to_string())?;
            entry.set_secret(&key).map_err(no_vault)?;
            key
        }
        Err(e) => return Err(no_vault(e)),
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
