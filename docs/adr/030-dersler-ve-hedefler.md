# ADR-030 — Dersler ve hedefler

Durum: Uygulandı

## Bağlam

Pomodoro odasında o turun hedefi yazılabiliyor ama tur bitince kayboluyor.
Kişi hangi derse ne kadar çalıştığını ve neyi bitirdiğini göremiyor.

## Kurallar

| Konu | Kural |
|---|---|
| Ders | Kişi başına en çok 20, adı en çok 60 karakter. |
| Hedef | Kişi başına en çok 200 (bitenler dahil), en çok 120 karakter. Bir derse bağlı ya da derssiz olabilir. |
| Tik | Geri alınabilir. Puan vermez. |
| Bu turun hedefi | Listeden seçilen hedef gruba görünür; tur sonunda "Bitti" denince listede de tiklenir. |
| Süre | Ders seçiliyken geçen odak süresi derse yazılır; bu hafta ve toplam gösterilir. Mola sayılmaz. |

## Kararlar

- **Liste kişiye aittir.** Bütün odalarda ve cihazlarda aynıdır. Ders adı, süre
  ve seçilmemiş hedefler yalnızca sahibinin yanıtında bulunur; başkasının
  kaydı istenirse "yok" yanıtı döner.
- **Seçmek paylaşmaktır.** Arayüz ilk seçimden önce hedefin gruba görüneceğini
  söyler ve onay ister; seçili satırda bu yazı durur.
- **Tik puan getirmez.** Kişi kendi beyan eder; puan yalnızca ölçülen süreden
  gelir (ADR-029).
- **Süreyi sunucu ölçer.** Ders süresi, seviye puanıyla aynı yerde ve aynı
  kayıtlardan işlenir: aynı süre iki kez sayılmaz, gün Türkiye saatiyle değişir.
  Tur içinde ders değişince önceki süre önceki derste kalır.
- **Ders silinince hedefleri ve süresi de silinir.** Puan ve seviye değişmez.

## Gizlilik

Dersler ve hedefler sunucuda **okunabilir** saklanır; uçtan uca şifreli değildir.
Sunucuyu işleten ve veritabanı yedeğine erişen kişi bunları okuyabilir. "Yalnızca
sen görürsün" sözü öteki kullanıcılar içindir. Tur hedefi de zaten böyle
saklanıyordu; süreyi sunucunun derse yazabilmesi için bu yol seçildi.

## Uyumluluk

Göç üç tablo ve boş geçilebilir sütunlar ekler. Oda yanıtına yalnızca `lessons`
alanı eklenir; eski istemci onu görmez, yeni istemci alan yoksa bölümü gizler.
