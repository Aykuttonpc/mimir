//! Masaüstü istemcisinin arayüzden bağımsız kısmı. Pencere yalnızca bunu çağırır;
//! aynı kod gerçek sunucuya karşı uçtan uca sınanır.

mod api;
pub mod background;
mod client;
pub mod commands;
mod group;
mod photo;
pub mod realtime;
mod room;
mod store;

pub use client::{Client, ConversationView, DeviceView, Friend, FriendRequest, Me, MessageView, SecurityView, SyncResult};
pub use mimir_crypto::group_flow::{GroupBlocker, GroupMember, GroupSecurityView};
pub use mimir_crypto::PeerTrust;
pub use photo::PhotoView;
pub use store::Store;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Sunucuya ulaşılamadı. Bağlantını kontrol et.")]
    Network,
    #[error("Oturum sona ermiş. Yeniden giriş yap.")]
    SignedOut,
    #[error("Bu cihaz hesabından kaldırıldı.")]
    DeviceRemoved,
    #[error("Bu sürüm artık desteklenmiyor. Mimir'i güncelle.")]
    UpgradeRequired,
    #[error("{}", describe(.1))]
    Refused(u16, String),
    #[error("Bu cihazdaki mesajlar başka bir hesaba ait. Önce o hesaptan çıkış yap.")]
    OtherAccount,
    #[error("Yerel veriler okunamadı: {0}")]
    Storage(String),
    #[error("Karşı tarafın cihazı değişmiş. Göndermeden önce güvenlik kodunu karşılaştırıp onayla.")]
    NeedsApproval,
    #[error("Karşı tarafın şifreli mesaj alabilen bir cihazı yok.")]
    NoDevices,
    #[error("Sunucu adresi https:// ile başlamalı.")]
    InsecureServer,
    #[error("Bilinmeyen komut: {0}")]
    BadCommand(String),
    #[error("Mesaj çok uzun.")]
    TooLong,
    #[error("Bu fotoğraf açılamadı ya da desteklenmiyor.")]
    BadPhoto,
    #[error("Fotoğraf artık yok.")]
    PhotoGone,
    #[error("Sohbet bulunamadı.")]
    NotFound,
    #[error("Grup henüz şifrelenemiyor. Uygulamasını güncellemesi beklenenler: {0}")]
    GroupNotReady(String),
    #[error("Bu cihaz grubun anahtarını bekliyor. Grup yöneticisi ya da öteki cihazın açılınca kendiliğinden gelir.")]
    GroupNotJoined,
    #[error("Grup şifreleme hatası: {0}")]
    Group(#[from] mimir_crypto::GroupError),
    #[error("Şifreleme hatası: {0}")]
    Crypto(#[from] mimir_crypto::CryptoError),
}

fn describe(code: &str) -> String {
    match code {
        "invalid_credentials" => "Kullanıcı adı ya da parola yanlış.",
        "account_not_active" => "Hesap henüz açılmamış. E-postandaki doğrulama bağlantısına tıkla, sonra yöneticinin onayını bekle.",
        "vpn_required" => "Yönetici hesabına yalnızca VPN açıkken girilir. VPN'i açıp yeniden dene.",
        "invalid_or_expired_invitation" => "Davet kodu geçersiz ya da süresi dolmuş.",
        "registration_failed" => "Bu e-posta ya da kullanıcı adı kullanılıyor.",
        "code_invalid_or_expired" => "Kod geçersiz ya da süresi dolmuş.",
        "too_many_active_codes" => "Kullanılmamış çok fazla bağlantın var. Eskilerin süresi bir günde dolar.",
        "friend_key_not_found" => "Bu anahtarla kimse bulunamadı.",
        "request_already_pending" => "Bu kişiyle aranızda bekleyen bir istek zaten var.",
        "already_friends" => "Zaten arkadaşsınız.",
        "cannot_friend_self" => "Kendi kodunu kullanamazsın.",
        "too_many_devices" => "Bu hesapta çok fazla cihaz var. Kullanmadıklarını kaldır.",
        "not_friends" => "Gruba yalnızca arkadaşlarını ekleyebilirsin.",
        "already_member" => "Bu kişi zaten grupta.",
        "encrypted_groups_unsupported" => "Sunucu henüz şifreli grup açamıyor. Grup kurulmadı.",
        "group_full" | "group_too_large" => "Grup dolu. En fazla 50 kişi olabilir.",
        "owner_cannot_leave_or_be_removed" => "Grubun sahibi gruptan çıkarılamaz.",
        "device_list_changed" | "group_not_ready" => "Bu sırada bir üyenin cihazları değişti. Yeniden dene.",
        "group_encrypted" | "encryption_required" => "Bu grup artık şifreli. Mimir'i güncelle.",
        "call_full" => "Arama dolu. En fazla 8 kişi konuşabilir.",
        "camera_full" => "Aynı anda en fazla 4 kamera açılabilir.",
        "screen_busy" => "Şu anda başka biri ekranını paylaşıyor.",
        "invalid_time" => "Tarih ya da saat geçmişte veya çok ileride.",
        "list_item_gone" => "Bu ders ya da hedef artık listende yok.",
        "invalid_name" => "Boş bırakılamaz.",
        "too_many_lessons" => "En çok 20 ders ekleyebilirsin.",
        "card_gone" => "Bu iş artık panoda yok ya da bitmiş.",
        "session_gone" => "Bu oturum artık takvimde yok.",
        "session_over" => "Bu oturumun zamanı geçti.",
        "too_many_sessions" => "Takvimde en çok 100 oturum bekleyebilir.",
        "timer_running" => "Sayaç zaten çalışıyor.",
        "invalid_video" => "Bu bir YouTube video bağlantısı değil.",
        "no_music" => "Odada çalan müzik yok.",
        "invalid_tags" => "Bir işe en çok 5 etiket konur, her biri en çok 24 harf.",
        "card_taken" => "Bu işi başka biri üstlenmiş.",
        "too_many_cards" => "Pano dolu. Bitmeyen işlerden bazılarını silip yer aç.",
        "not_yours" => "Bu işi yalnızca açan kişi ya da grup yöneticisi silebilir.",
        "not_member" => "Seçtiğin kişi artık grupta değil.",
        "invalid_state" => "Bu iş bu sütuna taşınamaz.",
        "too_many_tasks" => "En çok 200 hedef tutabilirsin. Bitenleri silip yer aç.",
        "current_password_incorrect" => "Şu anki parolan yanlış.",
        "last_admin" => "Bu sunucunun tek yöneticisisin. Hesabını silmeden önce başka bir yönetici gerekir.",
        "new_password_same_as_current" => "Yeni parola eskisiyle aynı olamaz.",
        "photo_too_large" => "Fotoğraf çok büyük.",
        "photo_incomplete" | "photo_empty" | "photo_conflict" | "length_required" => "Fotoğraf yüklenemedi. Yeniden dene.",
        "photo_quota" => "Teslim edilmeyi bekleyen çok fazla fotoğrafın var. Biraz sonra yeniden dene.",
        "photo_rate" => "Çok hızlı fotoğraf gönderiyorsun. Bir dakika sonra yeniden dene.",
        "storage_full" => "Sunucuda yer kalmadı. Yöneticiye haber ver.",
        "" => "Sunucu isteği reddetti.",
        other => return format!("Sunucu isteği reddetti ({other})."),
    }
    .to_owned()
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Storage(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
