# ADR-032 — Profil fotoğrafı

Durum: Uygulandı

## Bağlam

Kişiler yalnızca adlarının baş harfiyle görünüyor. Fotoğrafı arkadaşların
çevrimdışıyken de görmesi gerekir, yani bir yerde durması gerekir.

## Karar

- **Kendi sunucumuzda, veritabanında durur.** İstemci resmi 256×256 JPEG'e
  indirir; kişi başına birkaç on KB. Ayrı dosya deposu ya da dış hizmet yok,
  veritabanı yedeği fotoğrafları da kapsar.
- **Yalnızca ilgili kişiler görür:** kendisi, arkadaşları ve ortak sohbeti
  olanlar. Başkası isterse "yok" yanıtı döner.
- **Resim yeniden kodlanır**, konum gibi gizli bilgiler cihazda düşer. Sunucu
  da JPEG dışındakini ve ek bilgi bölümlerini kabul etmez ya da siler.
- **Değişen indirilir.** Her fotoğrafın bir sürümü var; istemci resmi sürümüne
  göre saklar, çıkışta siler.
- **Grup adında gösterilmez.** Grubun adı bir kişininkiyle aynı olabilir.

## Bilinen sınır

Fotoğraf uçtan uca şifreli değildir; sunucuyu yöneten görebilir. Şifrelemek
için anahtarın her yeni arkadaşa ve grup üyesine ayrıca dağıtılması gerekir.
Uygulama bunu fotoğraf seçilen yerde söyler.
