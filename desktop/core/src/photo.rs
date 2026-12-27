//! Fotoğraf gönderme ve alma. Yükleme ve indirme uzun sürebilir; şifreleme kilidi bu sırada tutulmaz.

use std::sync::{Mutex, MutexGuard};

use mimir_crypto::{body_kind, open_photo, photo_body, seal_photo, BodyKind, PhotoNote};
use serde::Serialize;
use serde_json::json;

use crate::api::now_ms;
use crate::store::{Photo, Row, Stored};
use crate::{Client, Error, Result};

/// Şifreli fotoğrafın sunucudaki üst sınırı; fazlası okunmadan bozuk sayılır.
const MAX_SEALED: u64 = 2 * 1024 * 1024 + 40;

#[derive(Default)]
pub(crate) struct Photos {
    /// Fotoğrafı inmeden alındısı verilmeyen mesajlar: sunucu dosyayı alındıyla siler.
    waiting: Mutex<Vec<(i64, String)>>,
    /// Yüklenmekte olanlar. Listede olmayan "sending" satırı yarım kalmıştır.
    uploading: Mutex<Vec<String>>,
    upload: Mutex<()>,
    download: Mutex<()>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoView {
    pub width: u32,
    pub height: u32,
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn note(row: &Row) -> Option<PhotoNote> {
    match body_kind(row.data.body.clone()) {
        BodyKind::Photo { note } if row.data.status != "unreadable" => Some(note),
        _ => None,
    }
}

pub(crate) fn view(row: &Row) -> Option<PhotoView> {
    note(row).map(|n| PhotoView { width: n.width, height: n.height })
}

impl Client {
    /// Fotoğrafı bu cihaza kaydeder ve gönderilecek mesajın kimliğini verir; yüklemeyi `retry` yapar.
    pub fn add_photo(&self, conversation: &str, jpeg: Vec<u8>) -> Result<String> {
        let sealed = seal_photo(jpeg).map_err(|_| Error::BadPhoto)?;
        let body = photo_body(sealed.note).map_err(|_| Error::BadPhoto)?;
        let _guard = self.lock();
        let session = self.session()?;
        let (id, now) = (uuid::Uuid::new_v4().to_string(), now_ms());
        self.store.save(&Row {
            id: id.clone(),
            conversation: conversation.to_owned(),
            created_at_ms: now,
            unread: false,
            data: Stored {
                sender: session.me.id.clone(),
                body,
                status: "sending".into(),
                edited: false,
                written_at_ms: now,
            },
        })?;
        self.store.put_photo(&id, Some(&sealed.photo))?;
        hold(&self.photos.uploading).push(id.clone());
        Ok(id)
    }

    pub(crate) fn send_photo(&self, id: &str) -> Result<()> {
        {
            let mut uploading = hold(&self.photos.uploading);
            if !uploading.iter().any(|u| u == id) {
                uploading.push(id.to_owned());
            }
        }
        let outcome = self.upload_and_deliver(id);
        hold(&self.photos.uploading).retain(|u| u != id);
        outcome
    }

    fn upload_and_deliver(&self, id: &str) -> Result<()> {
        let _turn = hold(&self.photos.upload);
        let session = self.session()?;
        let Some(row) = self.store.find(id)? else { return Ok(()) };
        if row.data.status == "sent" {
            return Ok(());
        }
        let body = self.upload(&row);
        let _guard = self.lock();
        // Yükleme sürerken silinmiş olabilir; yarım kalan dosyayı sunucu temizler.
        let Some(mut row) = self.store.find(id)? else { return Ok(()) };
        match body {
            Ok(body) => {
                row.data.body = body;
                self.store.save(&row)?;
                self.deliver(&session, &mut row)
            }
            Err(e) => {
                row.data.status = "failed".into();
                self.store.save(&row)?;
                Err(e)
            }
        }
    }

    /// Her deneme yeni anahtarla şifreler; sunucu yarım kalan öncekinin yerine bunu koyar.
    fn upload(&self, row: &Row) -> Result<String> {
        let Photo::Here(photo) = self.store.photo(&row.id)? else { return Err(Error::BadPhoto) };
        let sealed = seal_photo(photo).map_err(|_| Error::BadPhoto)?;
        let path = format!("api/photos/{}/{}", row.conversation, row.id);
        let reply = match self.api.upload(&path, &sealed.data) {
            Ok(reply) => reply,
            // Mesaj ulaşmış, yanıtı kaybolmuş: eski gövdeyle yinelemek yeter.
            Err(Error::Refused(409, code)) if code == "already_sent" => return Ok(row.data.body.clone()),
            Err(Error::Refused(429, code)) if code.is_empty() => return Err(Error::Refused(429, "photo_rate".into())),
            Err(e) => return Err(e),
        };
        let id = reply["id"].as_str().unwrap_or_default().to_owned();
        photo_body(PhotoNote { id, ..sealed.note }).map_err(|_| Error::Refused(200, "unexpected_reply".into()))
    }

    pub(crate) fn shown_status(&self, row: &Row) -> String {
        let stuck = row.data.status == "sending"
            && note(row).is_some()
            && !hold(&self.photos.uploading).contains(&row.id);
        if stuck { "failed".into() } else { row.data.status.clone() }
    }

    /// Fotoğrafı henüz inmemiş mesajı bekleyenlere yazar; `true` ise alındısı verilmemeli.
    pub(crate) fn wait_photo(&self, seq: i64, id: &str) -> Result<bool> {
        let missing = match self.store.find(id)? {
            Some(row) => note(&row).is_some() && matches!(self.store.photo(id)?, Photo::Unknown),
            None => false,
        };
        let mut waiting = hold(&self.photos.waiting);
        waiting.retain(|(s, _)| *s != seq);
        if missing {
            waiting.push((seq, id.to_owned()));
        }
        Ok(missing)
    }

    /// Bekleyen fotoğrafları indirir. Ağ hatasında kalanlar sunucuda bekler, sonra yeniden denenir.
    pub fn fetch_photos(&self) -> Result<()> {
        let waiting = hold(&self.photos.waiting).clone();
        let mut outcome = Ok(());
        for (_, id) in waiting {
            match self.photo(&id) {
                Ok(_) | Err(Error::NotFound | Error::PhotoGone) => {}
                Err(e @ (Error::Network | Error::SignedOut | Error::DeviceRemoved | Error::Refused(429, _))) => return Err(e),
                // Tek bozuk kayıt ötekilerin inmesini durdurmasın.
                Err(e) => outcome = Err(e),
            }
        }
        outcome
    }

    /// Çözülmüş JPEG. Bu cihazda yoksa indirilir, saklanır ve alındısı verilir.
    pub fn photo(&self, id: &str) -> Result<Vec<u8>> {
        // Cihazdaki fotoğraf, süren bir indirmeyi beklemesin.
        if let (Some(row), Photo::Here(photo)) = (self.store.find(id)?, self.store.photo(id)?) {
            let waiting = hold(&self.photos.waiting).iter().any(|(_, i)| i == id);
            if !waiting && note(&row).is_some() {
                return Ok(photo);
            }
        }
        let _turn = hold(&self.photos.download);
        let photo = self.load_photo(id);
        if matches!(photo, Ok(_) | Err(Error::NotFound | Error::PhotoGone)) {
            self.ack_photo(id)?;
        }
        photo
    }

    fn load_photo(&self, id: &str) -> Result<Vec<u8>> {
        let row = self.store.find(id)?.ok_or(Error::NotFound)?;
        let note = note(&row).ok_or(Error::NotFound)?;
        match self.store.photo(id)? {
            Photo::Here(photo) => return Ok(photo),
            Photo::Gone => return Err(Error::PhotoGone),
            Photo::Unknown => {}
        }
        let photo = match self.api.download(&format!("api/photos/{}", note.id), MAX_SEALED) {
            Ok(data) => open_photo(note, data).ok(),
            Err(Error::Refused(404, _)) => None,
            Err(e) => return Err(e),
        };
        self.store.put_photo(id, photo.as_deref())?;
        photo.ok_or(Error::PhotoGone)
    }

    fn ack_photo(&self, id: &str) -> Result<()> {
        let done: Vec<i64> = hold(&self.photos.waiting).iter().filter(|(_, i)| i == id).map(|(s, _)| *s).collect();
        if done.is_empty() {
            return Ok(());
        }
        // Alındı ulaşmazsa mesaj yeniden gelir; fotoğraf cihazda olduğundan o zaman onaylanır.
        self.api.send("POST", "api/messages/ack", Some(json!({ "seqs": done })))?;
        hold(&self.photos.waiting).retain(|(s, _)| !done.contains(s));
        Ok(())
    }

    pub(crate) fn forget_waiting_photos(&self) {
        hold(&self.photos.waiting).clear();
        hold(&self.photos.uploading).clear();
    }
}
