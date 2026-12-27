//! Yerel saklama. İçerik, gönderen ve kimlikler tek bir anahtarla şifrelenir; anahtar
//! işletim sisteminin anahtarlığında durur. Açıkta yalnızca sohbet kimliği ve zaman kalır.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use mimir_crypto::StatePart;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stored {
    pub sender: String,
    pub body: String,
    /// "sending" | "sent" | "failed" | "received" | "unreadable" | "notice"
    pub status: String,
    pub edited: bool,
    /// Uygulanan son içeriğin, gönderenin yazdığı zamanı: eski düzenleme yenisini ezmesin.
    pub written_at_ms: i64,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub id: String,
    pub conversation: String,
    pub created_at_ms: i64,
    pub unread: bool,
    pub data: Stored,
}

/// Bir mesajın fotoğrafının bu cihazdaki hâli.
pub enum Photo {
    Here(Vec<u8>),
    /// Sunucuda da kalmamış ya da bozuk; yeniden aranmaz.
    Gone,
    Unknown,
}

pub struct Store {
    db: Mutex<Connection>,
    key: [u8; 32],
}

fn wrong() -> Error {
    Error::Storage("anahtar uyuşmuyor ya da kayıt bozuk".into())
}

impl Store {
    pub fn open(path: &Path, key: [u8; 32]) -> Result<Self> {
        Self::init(Connection::open(path)?, key)
    }

    pub fn in_memory(key: [u8; 32]) -> Result<Self> {
        Self::init(Connection::open_in_memory()?, key)
    }

    fn init(db: Connection, key: [u8; 32]) -> Result<Self> {
        db.execute_batch(
            // Tetikleyici yalnızca DELETE'te çalışır; REPLACE ile güncellenen mesajın fotoğrafı kalır.
            "PRAGMA journal_mode = WAL;
             PRAGMA secure_delete = ON;
             CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, value BLOB NOT NULL);
             CREATE TABLE IF NOT EXISTS messages (
                 id TEXT PRIMARY KEY, conversation TEXT NOT NULL, created_at INTEGER NOT NULL,
                 unread INTEGER NOT NULL, data BLOB NOT NULL);
             CREATE INDEX IF NOT EXISTS messages_by_time ON messages (conversation, created_at);
             CREATE TABLE IF NOT EXISTS photos (id TEXT PRIMARY KEY, data BLOB);
             CREATE TRIGGER IF NOT EXISTS photos_follow AFTER DELETE ON messages
                 BEGIN DELETE FROM photos WHERE id = OLD.id; END;",
        )?;
        Ok(Self { db: Mutex::new(db), key })
    }

    pub fn key(&self) -> Vec<u8> {
        self.key.to_vec()
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    // Etiket kaydın yerini bağlar: şifreli bir satır başka bir satırın yerine konamaz.
    fn seal<T: Serialize>(&self, label: &str, value: &T) -> Result<Vec<u8>> {
        self.seal_bytes(label, &serde_json::to_vec(value).map_err(|e| Error::Storage(e.to_string()))?)
    }

    fn seal_bytes(&self, label: &str, plain: &[u8]) -> Result<Vec<u8>> {
        let mut nonce = [0u8; 24];
        getrandom::fill(&mut nonce).map_err(|e| Error::Storage(e.to_string()))?;
        let body = XChaCha20Poly1305::new((&self.key).into())
            .encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad: label.as_bytes() })
            .map_err(|_| Error::Storage("şifrelenemedi".into()))?;
        Ok([nonce.as_slice(), &body].concat())
    }

    fn open_sealed<T: DeserializeOwned>(&self, label: &str, blob: &[u8]) -> Result<T> {
        serde_json::from_slice(&self.open_bytes(label, blob)?).map_err(|_| wrong())
    }

    fn open_bytes(&self, label: &str, blob: &[u8]) -> Result<Vec<u8>> {
        if blob.len() < 24 {
            return Err(wrong());
        }
        let (nonce, body) = blob.split_at(24);
        XChaCha20Poly1305::new((&self.key).into())
            .decrypt(XNonce::from_slice(nonce), Payload { msg: body, aad: label.as_bytes() })
            .map_err(|_| wrong())
    }

    pub fn put<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let blob = self.seal(key, value)?;
        self.db().execute("INSERT OR REPLACE INTO kv (key, value) VALUES (?1, ?2)", params![key, blob])?;
        Ok(())
    }

    /// Okunamayan kayıt hatadır, "yok" değil: bozuk kimliğin yerine sessizce yenisi üretilmesin.
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let blob: Option<Vec<u8>> = self
            .db()
            .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
            .optional()?;
        blob.map(|b| self.open_sealed(key, &b)).transpose()
    }

    /// Grup durumunun parçaları. Değer zaten şifreli ve adına bağlıdır; ikinci kez şifrelenmez.
    pub fn parts(&self) -> Result<Vec<StatePart>> {
        let db = self.db();
        let mut statement = db.prepare("SELECT substr(key, 5), value FROM kv WHERE key LIKE 'mls:%'")?;
        let rows = statement.query_map([], |r| {
            let value: Vec<u8> = r.get(1)?;
            Ok(StatePart { name: r.get(0)?, value: Some(String::from_utf8_lossy(&value).into_owned()) })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Hepsi ya da hiçbiri: anahtar paketi silinip davetle gelen grup yazılmadan kalmasın.
    pub fn save_parts(&self, parts: &[StatePart]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for part in parts {
            let key = format!("mls:{}", part.name);
            match &part.value {
                Some(value) => tx.execute(
                    "INSERT OR REPLACE INTO kv (key, value) VALUES (?1, ?2)",
                    params![key, value.as_bytes()],
                )?,
                None => tx.execute("DELETE FROM kv WHERE key = ?1", [key])?,
            };
        }
        tx.commit()?;
        Ok(())
    }

    pub fn remove(&self, key: &str) -> Result<()> {
        self.db().execute("DELETE FROM kv WHERE key = ?1", [key])?;
        Ok(())
    }

    pub fn save(&self, row: &Row) -> Result<()> {
        let blob = self.seal(&row.id, &row.data)?;
        self.db().execute(
            "INSERT OR REPLACE INTO messages (id, conversation, created_at, unread, data)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![row.id, row.conversation, row.created_at_ms, row.unread, blob],
        )?;
        Ok(())
    }

    pub fn find(&self, id: &str) -> Result<Option<Row>> {
        Ok(self.select("WHERE id = ?1", params![id])?.pop())
    }

    /// Eskiden yeniye, `before` anından önceki son `limit` mesaj.
    pub fn page(&self, conversation: &str, before: Option<i64>, limit: u32) -> Result<Vec<Row>> {
        let mut rows = self.select(
            "WHERE conversation = ?1 AND created_at < ?2 ORDER BY created_at DESC, rowid DESC LIMIT ?3",
            params![conversation, before.unwrap_or(i64::MAX), limit],
        )?;
        rows.reverse();
        Ok(rows)
    }

    fn select(&self, tail: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<Row>> {
        let raw: Vec<(String, String, i64, bool, Vec<u8>)> = {
            let db = self.db();
            let mut statement = db.prepare(&format!(
                "SELECT id, conversation, created_at, unread, data FROM messages {tail}"
            ))?;
            let rows = statement
                .query_map(args, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        raw.into_iter()
            .map(|(id, conversation, created_at_ms, unread, blob)| {
                let data = self.open_sealed(&id, &blob)?;
                Ok(Row { id, conversation, created_at_ms, unread, data })
            })
            .collect()
    }

    /// `None`: fotoğraf artık alınamaz. Mesaj bu arada silindiyse yazılmaz, yetim kalmaz.
    pub fn put_photo(&self, id: &str, photo: Option<&[u8]>) -> Result<()> {
        let blob = photo.map(|p| self.seal_bytes(&format!("photo:{id}"), p)).transpose()?;
        self.db().execute(
            "INSERT OR REPLACE INTO photos (id, data) SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM messages WHERE id = ?1)",
            params![id, blob],
        )?;
        Ok(())
    }

    pub fn photo(&self, id: &str) -> Result<Photo> {
        let blob: Option<Option<Vec<u8>>> =
            self.db().query_row("SELECT data FROM photos WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        Ok(match blob {
            None => Photo::Unknown,
            Some(None) => Photo::Gone,
            Some(Some(blob)) => Photo::Here(self.open_bytes(&format!("photo:{id}"), &blob)?),
        })
    }

    pub fn unread_count(&self, conversation: &str) -> Result<u32> {
        Ok(self.db().query_row(
            "SELECT COUNT(*) FROM messages WHERE conversation = ?1 AND unread = 1",
            [conversation],
            |r| r.get(0),
        )?)
    }

    pub fn mark_read(&self, conversation: &str) -> Result<bool> {
        let changed = self
            .db()
            .execute("UPDATE messages SET unread = 0 WHERE conversation = ?1 AND unread = 1", [conversation])?;
        Ok(changed > 0)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.db().execute("DELETE FROM messages WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn delete_conversation(&self, conversation: &str) -> Result<()> {
        self.db().execute("DELETE FROM messages WHERE conversation = ?1", [conversation])?;
        Ok(())
    }

    /// Çıkışta her şeyi siler.
    pub fn wipe(&self) -> Result<()> {
        self.db().execute_batch("DELETE FROM messages; DELETE FROM kv; VACUUM;")?;
        Ok(())
    }
}
