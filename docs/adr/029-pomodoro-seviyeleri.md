# ADR-029 — Pomodoro seviyeleri

Durum: Uygulandı

## Bağlam

Pomodoro odasında haftalık yarış var, ama pazartesi sıfırlanıyor; kişinin
kendi ilerlemesi hiçbir yerde birikmiyor. Seviye, günlük hedef ve seri bunu
tamamlar. Kurallar az ve odada tek ekranda okunur olmalı.

## Kurallar

| Konu | Kural |
|---|---|
| Puan | 1 odak dakikası 1 puan. Günde en çok 12 saat sayılır. |
| Günlük hedef | Kişi seçer (15–600 dakika). Tamamlanınca günde bir kez hedefin beşte biri kadar bonus. |
| Haftalık grup hedefi | Odanın var olan hedefi. Tamamlanınca o hafta odada en az 25 dakika çalışan herkese 60 puan, kişi başına haftada bir kez. |
| Pano kartı | Üzerinde en az 10 dakika çalışılan kart bitince 10 puan, günde en çok 5 kart (ADR-034). |
| Seri | En az 15 dakika çalışılan art arda günler. Bugün bitmeden bozulmaz. |
| Rozet | Yedi tane, her simgeye bir tane. |

Kademeler: Yolcu 0, Kürekçi 100, Ateş bekçisi 300, Demirci 700, Boynuz çalan
1500, Kuzgun yoldaşı 3000, Rün ustası 6000, Kuyu bekçisi 11000, Mimir'in dostu
18000, Bilge göz 30000.

Seviye kişiye aittir, bütün odalarda aynıdır. Grup arkadaşları yalnızca seviyeyi
ve seriyi görür; günlük hedef ve rozetler kişinin kendisine gösterilir.

## Kararlar

- **Puan istemciden alınmaz.** Kaynak, sunucunun ölçtüğü `pomodoro_focus`
  kayıtlarıdır. `pomodoro_days` kişinin gün toplamını tutar; dakika toplamdan
  hesaplanır, turları bölmek puanı artırmaz.
- **Aynı süre bir kez sayılır.** Kişinin sayılan son anı (`CountedUntil`)
  tutulur, ondan önceki süre yeniden sayılmaz. İki odada birden oturan kişi en
  kötü durumda eksik puan alır, fazla almaz.
- **Hedef gün içinde yalnızca büyür.** Küçültülen, kaldırılan ya da bugünkü
  çalışmanın zaten geçtiği hedef ertesi gün geçerli olur. Haftalık bonusun
  hedefi de hafta içinde aynı biçimde yalnızca büyür.
- **Gün, Türkiye saatiyle değişir.** Haftalık yarış da böyledir; istemcinin
  saat dilimi kullanılmaz. Gece yarısını aşan tur iki güne bölünür.
- **Eski kayıtlar sayılır.** Sunucu açılırken sayılmamış kayıtları işler. Geçmiş
  günler için hedef bonusu verilmez, akışa haber yazılmaz.
- **Grup silinince seviye düşmez.** Gün toplamları gruba bağlı değildir.

## Uyumluluk

Göç üç tablo ekler, var olanlara dokunmaz. Oda yanıtına yalnızca `levels` alanı
eklenir; eski istemci onu görmez, yeni istemci alan yoksa bölümü gizler.
