# ADR-037 — Pomodoro takvimi

Durum: Hazır, yayınlanmadı

## Karar

- Odadaki tek "planlı oturum" ayarı kalkar. Yönetici sayacı istediği an başlatır.
- İleriye dönük oturumlar ayrı Takvim sekmesinde durur. Eski plan takvime taşınır.
- Oturum yalnız duyurudur; vakti gelince sayaç kendiliğinden başlamaz.
- Takvim kayıtları sunucuda açık durur: başlangıç, bitiş ve gelecek kişiler. Mesaj içeriği değildir.
- Oturum eklenince ve bitmemiş oturum iptal edilince öteki üyelere bildirim ve e-posta gider. Postada grup adı, ekleyenin adı ve saat yazar; bunlar posta sağlayıcısından geçer.
- Tur sayısı ve uzun mola yoktur. Yönetici yalnız çalışma ve mola dakikasını belirler, sayaç ikisi arasında döner.
