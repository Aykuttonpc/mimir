# ADR-038 — Odada ortak müzik

Durum: Hazır, yayınlanmadı

## Karar

- Her üye bir YouTube bağlantısını açar, duraklatır, kapatır (`/çal`, `/dur`, `/devam`, `/kapat`).
- Sunucu yalnız video kimliğini, konumu ve açanı bellekte tutar; yeniden başlayınca unutur.
  Ses sunucudan geçmez, herkes videoyu YouTube'dan kendisi alır.
- Başkasının açtığı müzikte kişi "Katıl" demeden Google'a bağlanılmaz: Google IP adresini görür.
- Oynatıcı uygulamanın içinde değil, sunucudaki ayrı `/muzik` sayfasında çalışır.
  YouTube'un kodu mesajlara ve anahtarlara erişemez.
- Telefonda uygulama içinde çalmaz; kart denetler ve YouTube'u aynı saniyeden açar.

## Bilinen sınırlar

- Bazı videoların sahibi gömülü oynatmayı kapatır; o zaman "YouTube'da aç" kalır.
- Ters vekil `/muzik` için çerçeve yasağını kaldırmalıdır, yoksa oynatıcı açılmaz.
- Linux AppImage ortam eklentilerini taşımak zorundadır; paket büyür.
- Linux'ta video işlemciyle çözülür: NVIDIA çözücüsü (`nvcodec`) WebKit'in sayfa sürecini kilitliyor.
