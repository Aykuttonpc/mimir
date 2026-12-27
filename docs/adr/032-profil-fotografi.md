# ADR-032 — Profil fotoğrafı

Durum: Uygulandı

## Bağlam

Kişiler yalnızca adlarının baş harfiyle görünüyor. Fotoğrafı arkadaşların
çevrimdışıyken de görmesi gerekir, yani bir yerde durması gerekir. Sunucuyu
yönetenin fotoğrafı görebilmesi kabul edilmedi.

## Karar

- **Fotoğraf cihazda şifrelenir.** İstemci resmi 256×256 JPEG'e indirir, konum
  gibi gizli bilgileri siler ve her fotoğrafa özel rastgele bir anahtarla
  şifreler. Sunucu yalnızca şifreli baytı tutar.
- **Anahtar uçtan uca şifreli kanaldan gider.** Arkadaşların onaylı cihazlarının
  her birine, mesajlarla aynı oturumla (ADR-024) ayrı ayrı mühürlenir. Kendi
  öbür cihazlarımız da aynı yolla alır.
- **Yalnızca arkadaşlar görür.** Aynı grupta olmak yetmez.
- **Şifreli dosya kendi veritabanımızda durur.** Kişi başına en çok 96 KB; ayrı
  dosya deposu ya da dış hizmet yok.
- **Anahtar sürüme bağlıdır.** Mühürlü notta sürüm, boyut ve özet yazar; sunucu
  başka bir dosya ya da eski anahtar verirse fotoğraf açılmaz.
- **Cihazda da şifreli saklanır**, çıkışta silinir.
- **Grup adında gösterilmez.** Grubun adı bir kişininkiyle aynı olabilir.

## Bilinen sınırlar

- Sunucu kimin fotoğrafı olduğunu, ne zaman değiştiğini ve yaklaşık boyutunu
  görür.
- Yeni arkadaş ya da yeni cihaz, anahtarı fotoğraf sahibinin bir cihazı
  çevrimiçi olunca alır.
- Güven, mesajlardakiyle aynıdır: kötü niyetli bir sunucu ilk temasta sahte
  arkadaş ya da cihaz gösterebilir. Sahte arkadaş listede görünür.
- Arkadaşlıktan çıkarılan kişi gördüğü fotoğrafı saklamış olabilir; yeni
  fotoğraf yeni anahtarla gider ve ona ulaşmaz.
- Bütün cihazlarını sıfırlayan kişi fotoğrafını yeniden seçer.
