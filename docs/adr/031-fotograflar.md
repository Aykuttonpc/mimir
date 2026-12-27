# ADR-031 — Sohbette fotoğraf

Durum: Uygulandı

## Bağlam

Sohbette yalnızca metin gidiyordu. Fotoğraf eklenirken sunucunun birebir içeriği
görememesi ve teslim edileni silmesi (ADR-025) korunmalı.

## Kararlar

1. **Cihazda küçültme.** Uzun kenar en çok 2048 piksel, en çok 2 MB, yeniden kodlanmış
   JPEG. Konum ve öteki EXIF bilgisi gider; `crypto/` şifrelemeden önce ayrıca ayıklar.
2. **Fotoğraf başına anahtar.** XChaCha20-Poly1305, her gönderimde yeni rastgele anahtar.
   Şifreleme yalnızca `crypto/src/photo.rs` içindedir.
3. **Anahtar mesajın içinde gider.** Gövde
   `Fotoğraf (görmek için Mimir'i güncelle)` satırı ve ardından `mimir-foto:1:<base64>`
   satırıdır: dosya kimliği, anahtar, şifreli baytların SHA-256 özeti, boyut, en ve boy.
   Eski sürüm ilk satırı okunur metin olarak gösterir. Biçim taşıyıcıdan bağımsızdır;
   grup şifrelemesi gelince değişmez. Elle yazılan aynı biçimdeki metin ek sayılmaz.
4. **Sunucu şifreli dosyayı diskte tutar.** Önce dosya, sonra mesaj gönderilir. Üye
   olmayana 404 döner. Dosya, mesajıyla birlikte (son alındı, silme ya da süre dolması)
   silinir; mesajı hiç gelmeyen yükleme bir gün sonra temizlenir.
5. **Alındı fotoğraftan sonra.** Cihaz, fotoğrafı saklamadan ya da artık olmadığını
   öğrenmeden mesaja alındı vermez; yoksa sunucu dosyayı erken silerdi.
6. **Sınırlar.** Dakikada 20 yükleme, kişi başı teslim bekleyen 200 MB, diskte en az
   5 GB boşluk. Alınan fotoğrafın boyutu, özeti ve piksel sınırı açılmadan doğrulanır.

## Sonuçları

- Sunucu fotoğrafın boyunu, zamanını, kimden hangi sohbete gittiğini görür.
- Şifreliye çevrilmemiş grupta anahtar sunucudan açık geçer; sunucu o fotoğrafı
  açabilir. Çevrilmiş grupta anahtar da şifrelidir (ADR-028).
- Fotoğraflar cihazda şifreli durur; yedeği yoktur.
- Sunucuda kalıcı bir klasör gerekir (`Photos__Directory`). Bir kopya API için yeterlidir;
  birden çok sunucu ortak depo ister.
