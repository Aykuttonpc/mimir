# ADR-025 — Mesajlar cihazda durur, sunucu teslimde siler

Durum: Kabul edildi (2026-12-21)

## Bağlam

Uçtan uca şifrelemeden (ADR-024) sonra sunucu içeriği okuyamıyor ama şifreli
zarfları süresiz saklıyordu. Saklanan her zarf, kimin kiminle ne zaman
yazıştığının kalıcı kaydıdır.

## Karar

1. **Sunucu bir posta kutusudur, arşiv değil.** Her mesaj için, sohbetteki her
   üyeye bir teslim satırı (`message_deliveries`) açılır. Cihaz mesajı kendi
   deposuna yazınca alındı bildirir; satır silinir. Son satır da silinince
   mesajın kendisi sunucudan silinir.
2. **Geçmiş cihazdadır.** Android, mesajları Keystore ile korunan anahtarla
   şifreli yerel bir depoda tutar. Sohbet ekranı, son mesaj önizlemesi ve
   okunmamış sayısı bu depodan gelir.
3. **Push yalnızca "uyan" der.** Bildirim işareti gönderen, sohbet ya da içerik
   taşımaz. Cihaz bekleyenleri indirir, bildirimi kendi üretir.
4. **Teslim edilemeyen mesaj 30 gün bekler,** sonra silinir.
5. **Düzenleme ve silme** sunucuda artık bulunmayan mesajlar için de çalışır:
   istek yeni bir teslim olarak kuyruğa girer, sahibini alıcı cihaz kendi
   kaydındaki gönderenle karşılaştırarak doğrular.

## Sonuçlar

- Uygulamayı silen ya da telefon değiştiren kişi geçmişini kaybeder; yedek yok.
- Kullanıcı başına tek teslim satırı var: ikinci bir cihaz, ilkinin aldığı
  mesajı göremez. Çoklu cihaz gelirse teslim cihaz başına tutulmalı.
- Güncellenmemiş istemciler (iOS dahil) eski listeleme ucuyla çalışmaya devam
  eder; alındı bildirmedikleri için mesajları 30 gün sunucuda kalır.
