//! Pencerenin göstereceği son kareler. Pencere kareyi kendisi ister; yetişemezse ara kareler atlanır.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tokio::sync::Notify;

use crate::frame::Frame;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Camera,
    Screen,
}

/// Oturum kimliği ve görüntü türü.
pub type Key = (String, Kind);

#[derive(Default)]
pub struct Hub {
    frames: Mutex<HashMap<Key, (u32, Frame)>>,
    /// Kapalı olduğu söylenen kamera ya da ekranın karesi gelse de gösterilmez.
    shown: Mutex<HashSet<Key>>,
    arrived: Notify,
    /// Bütün görüntüler için ortak: kapatılıp açılan kamera eski numaraya denk gelmesin.
    count: AtomicU32,
}

impl Hub {
    /// Gösterilecekler; listeden düşenin son karesi de silinir.
    pub fn show(&self, keys: HashSet<Key>) {
        let mut shown = self.shown.lock().unwrap();
        self.frames.lock().unwrap().retain(|key, _| keys.contains(key));
        *shown = keys;
    }

    pub fn shown(&self, key: &Key) -> bool {
        self.shown.lock().unwrap().contains(key)
    }

    pub fn put(&self, key: &Key, frame: Frame) {
        let shown = self.shown.lock().unwrap();
        if !shown.contains(key) {
            return;
        }
        let mut frames = self.frames.lock().unwrap();
        let seq = self.count.fetch_add(1, Ordering::Relaxed).wrapping_add(1).max(1);
        frames.insert(key.clone(), (seq, frame));
        drop((frames, shown));
        self.arrived.notify_waiters();
    }

    pub fn latest(&self, key: &Key) -> Option<(u32, Frame)> {
        self.frames.lock().unwrap().get(key).cloned()
    }

    /// `after` numaralı kareden sonrakini bekler; süre dolarsa None.
    pub async fn next(&self, key: &Key, after: u32, wait: Duration) -> Option<(u32, Frame)> {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            let arrived = self.arrived.notified();
            tokio::pin!(arrived);
            arrived.as_mut().enable();
            match self.latest(key) {
                Some((seq, frame)) if seq != after => return Some((seq, frame)),
                _ => tokio::time::timeout_at(deadline, arrived).await.ok()?,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libwebrtc::video_frame::I420Buffer;

    #[tokio::test]
    async fn slow_reader_gets_only_the_newest() {
        let hub = Hub::default();
        let key = ("a".to_owned(), Kind::Camera);
        let wait = Duration::from_millis(20);
        hub.put(&key, Frame::new(I420Buffer::new_black(16, 16)));
        assert!(hub.latest(&key).is_none(), "izin verilmeyen kare saklandı");
        hub.show(HashSet::from([key.clone()]));
        assert!(hub.next(&key, 0, wait).await.is_none());
        for _ in 0..3 {
            hub.put(&key, Frame::new(I420Buffer::new_black(16, 16)));
        }
        assert_eq!(hub.next(&key, 1, wait).await.unwrap().0, 3);
        assert!(hub.next(&key, 3, wait).await.is_none());
        hub.show(HashSet::new());
        assert!(hub.latest(&key).is_none());
    }
}
