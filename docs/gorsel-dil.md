# Görsel dil

Fikir tek cümle: gece, kuyunun başındasın. Yüzeyler koyu taş ve gece suyu, metin eski kâğıt rengi, ışık iki yerden gelir: sudan mavi, pirinçten altın. Sohbet sade kalır; zenginlik pomodoro odasında, kürsüde ve kuyudadır.

Kaynak: `desktop/app/ui/style.css` başındaki değişkenler. Android aynı değerleri kendi temasına yazar.

## Renkler

| Ad | Koyu | Açık | Nerede |
|---|---|---|---|
| `bg` | `#0d1319` | `#f8f4ea` | Pencere zemini |
| `panel` | `#131b23` | `#efe8d9` | Yan sütun, gömülü kart |
| `raised` | `#1b2530` | `#fffdf8` | Karşı tarafın balonu, giriş kutusu, pencere |
| `hover` | `#253241` | `#e6dcc7` | Üstüne gelinen ya da basılan satır, düğme |
| `line` | `#293542` | `#dbd0ba` | Süs çizgisi, ayraç |
| `edge` | `#61738a` | `#8a7f68` | Giriş kutusu ve ikincil düğme kenarı (3:1) |
| `text` | `#ece6d8` | `#1b1d22` | Metin |
| `quiet` | `#a9a598` | `#5f5747` | İkincil metin |
| `primary` / `on-primary` | `#8fbbe6` / `#06213c` | `#1f4468` / `#ffffff` | Ana eylem: **su** |
| `water` / `wave` | mavi, %18 / %55 | mavi, %20 / %50 | Kuyunun ışığı; yalnızca zeminde ve yarış çizgisinde, yazıda değil |
| `mine` | `#1f3d5e` | `#d3e2f1` | Kendi balonun |
| `accent` | `#e5c07b` | `#7a5216` | Seçili, okunmamış, odak halkası: **pirinç** |
| `ok` | `#8fcaa5` | `#28603f` | Şifreli, konuşuyor, tamam |
| `error` | `#f49a92` | `#a3271f` | Hata, silme, kapalı mikrofon |
| `warn-bg` / `warn-text` | `#4a3617` / `#f7e6c4` | `#f4e2bd` / `#3d2a0a` | Onay isteyen şerit |

- Mavi yalnızca "bas" demektir, altın yalnızca "buraya bak". Bir ekranda tek dolu mavi düğme olur.
- Metin her yüzeyde en az 4,5:1. `edge` metin rengi değildir. Rengin söylediğini yazı ya da simge de söyler.
- Odak `#d6453d`, mola `#2f9a63` yalnızca odadaki halkada; o renkte küçük yazı yazılmaz.
- Kürsü madenleri: altın `#e0ab3a`, gümüş `#c3ccd6`, tunç `#b9723f`.

## Yazı

Başlık yazısı serif: Georgia, yoksa Noto Serif. Geri kalan her şey sistem yazısı. Dışarıdan yazı tipi yüklenmez.

| Boy | Ağırlık | Nerede |
|---|---|---|
| 34 serif | 600 | Giriş ekranı, indirme sayfası |
| 22 serif | 600 | Pencere başlığı, marka, boş ekran |
| 18 serif | 600 | Sohbet başlığı, oda bölüm başlığı |
| 15 | 400, ad ve düğmede 600 | Metin, liste, mesaj |
| 13 | 400 | Son mesaj, açıklama, durum |
| 12 | 400, sayaçta 700 | Saat, rozet |

Rakam yan yana değişiyorsa (saat, süre) eş genişlikte rakam kullanılır. Cümle düzeni: yalnızca ilk harf büyük, hepsi büyük harf yok.

## Boşluk, köşe, derinlik

- Boşluk: 4, 8, 12, 16, 24, 32, 48. Satır içi 12, ekran kenarı 24 (telefonda 16).
- Köşe: düğme ve kutu 10, balon ve kart 14, pencere 18, hap 99. Balonun sahibine bakan alt köşesi 4.
- Dokunma alanı PC'de en az 36, telefonda 44 (Android 48).
- Kart çizgiyle değil ton farkıyla ayrılır. Gölge yalnızca gerçekten üstte duran şeyde: pencere, sabit arama çubuğu.

## Parçalar

- **Düğme:** ana (dolu `primary`), ikincil (`edge` çizgili), tehlikeli (`error` yazılı, çizgili). Bağlantı düğmesi altı çizili.
- **Liste satırı:** 40'lık yuvarlak resim, ad 15/600, altında 13 `quiet`, sağda saat ve altın sayaç. Seçili satır `hover` zeminli, solunda 3'lük altın çizgi.
- **Kişi resmi:** adın baş harfi, serif, kişiye sabit renk `hsl(h 45% 32%)` üstüne beyaz. Pomodoro grubunda kuyu resmi, düz grupta baş harf.
- **Balon:** kendi balonun sağda `mine`, karşı taraf solda `raised`. Saat balonun yanında, küçük.
- **Boş ekran:** kuyu resmi, altında tek cümle. Süs metni eklenmez.
- **Mikrofon:** simge ve yazı birlikte. Kapalıyken simgenin üstü çizili, düğme dolu `error`.
- **Oda:** sayaç halkasını çeviren 24 run taşı süre ilerledikçe yanar. Runlar yalnızca odada ve tur sonu sahnesinde kullanılır.

## Hareket

Renk 120 ms, yer değiştirme 180 ms, `ease-out`. Kendiliğinden dönen tek yer oda (halka, tekne, 3B ödüller) ve Mimir’in Hikâyesi. Sistemde animasyon kapalıysa hiçbiri oynamaz; yerini duran hâli alır, bilgi kaybolmaz.

Tur sonu sahnesi yalnızca odak süresi gerçekten dolunca, 6 saniye (uzun molada ve son turda 7) oynar; dokunma ve Esc kapatır, arama düğmelerini örtmez. İki temada da gecedir. Sözler `tur.js` içindedir: kısa, özgün, mitolojiye uygun; alıntı gibi gösterilmez.

Mimir’in Hikâyesi tur sonuyla aynı gece ışığını ve taş dokusunu kullanır. Kamera anlatıyla gezer, sahneyi tutan elde kalır, bırakınca anlatıya döner. Hareket kapalıyken kamera kendiliğinden kıpırdamaz, elle döndürme kalır. Metin `hikaye-metin.js` içindedir; Edda kaynakları ayrışıyorsa bu söylenir, süs ayrıntı kaynak gibi gösterilmez.

## Resimler

`desktop/app/ui/odul/*.webp`, 256 px, saydam zemin. En küçük 24 birimde kullanılır; daha küçüğünde çizgi simge gerekir. Resim süs olduğundan erişilebilir adı boştur, adı yanındaki yazı ya da düğme taşır.

Tur sonu modelleri `tasarim/tur/uret.py` ile Blender'da üretilir (`odul/tur-*.glb`). `odul/tur-*.webp` sahnelerin 900 px duran hâlidir; hareket kapalıyken ya da WebGL yokken görünür.

Hikâye modelleri `tasarim/hikaye/hikaye.py` ile üretilir (`odul/hikaye-*.glb`), tur sonu modelleriyle ortak kullanılır. `odul/hikaye-*.webp` bölümlerin 800 px duran hâlidir; listede ve WebGL yokken görünür.
