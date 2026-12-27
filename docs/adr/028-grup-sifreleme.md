# ADR-028 — Grup mesajlarının uçtan uca şifrelenmesi (MLS)

Durum: Kabul edildi (2026-12-27)

## Bağlam

Birebir mesaj ve arama sinyali Olm ile uçtan uca şifreli (ADR-024). Grup mesajı
sunucuya düz gidiyor, sunucu okuyabiliyor. ADR-024 ikinci aşama için Megolm
diyordu; yol haritasının üçüncü adımında MLS'e (RFC 9420) geçildi: üye çıkınca
anahtar bütün grup için tek işlemle değişir ve üyelik değişikliği imzalıdır,
yani sunucu gruba sessizce kimse ekleyemez.

Sınırlar: grup en çok 50 kişi, bir kişinin birden çok cihazı olabilir, mesaj
sunucuda teslime kadar durur (ADR-025), sürümü eski istemciler geçişe kadar
çalışmaya devam etmelidir.

## Karar

### Kitaplık

| Konu | Seçim | Neden |
|---|---|---|
| MLS | OpenMLS 0.10.0, sürüm sabit (`=0.10.0`) | MIT lisanslı, saf Rust, 2026'da bağımsız denetimden geçti. Kök ağacını kendimiz yazmak denetlenmemiş kripto demekti. |
| Kripto sağlayıcı | `openmls_rust_crypto` 0.7.0 | Saf Rust; vodozemac ile aynı dalek ailesi, armv7 dahil bütün hedeflerde derlenir. libcrux sağlayıcısı daha genç. |
| Şifre takımı | `MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519` | Cihaz kimliği zaten Ed25519. ChaCha20, AES komutu olmayan telefonda da sabit zamanlıdır. |

0.10.0 altına inilmez: çıkarılmış üyenin dış commit ile geri dönmesi
(GHSA-94v4-rg25-x625), bozuk mesajın anahtar tüketmesi (GHSA-p276-g3f3-wwgh) ve
sınırsız özyineleme (GHSA-gc79-23g3-8g52) bu sürümde kapandı.

0.10.0'da kalan ve bizim önlediğimiz iki kusur:

- Bekleyen commit varken yenisi kurulursa eskisi sessizce ezilir. Çekirdek
  bekleyen commit varken yeni commit kurmaz.
- Güncellenen ya da bırakılan grubun eski özel anahtarları depoda kalabilir.
  Her grubun ayrı deposu vardır; bırakılan grubun deposu bütünüyle silinir,
  her dönem değişiminde artık anahtarlar temizlenir.

`openmls_memory_storage` "deneme içindir" uyarısı taşır, çünkü kalıcı değildir.
Yalnızca çalışma belleği olarak kullanılır; kalıcılığı ve şifrelemeyi çekirdek yapar.

### Kimlik: ikinci bir güven sistemi yok

MLS yaprağının imza anahtarı, cihazın bugünkü Ed25519 kimlik anahtarıdır.
Kimlik bilgisi (`basic`) `{kullanıcı}:{curve25519}` metnidir. Yaprak ancak rehberde
sabitlenmiş cihazla iki anahtarı da tutuyorsa o cihaz sayılır. İlk görüşte
sabitleme, yeni cihaz onayı, kendi cihazını onaylama ve güvenlik kodu olduğu
gibi geçerlidir. MLS imzaları `MLS 1.0 ` etiketiyle başlar; Mimir'in kendi imzaları
(`mimir-device:`, `mimir-approve:`, tek kullanımlık anahtar) o biçimde olamaz.

Yaprak durumları: **güvenilir**, **onay bekliyor**, **gitmiş** (rehberden silinmiş),
**tanınmıyor** (rehberde yok ya da anahtarı tutmuyor). Gruba yazmadan önce bütün
yapraklar güvenilir olmalıdır. Onay bekleyen varsa birebirdeki gibi kullanıcıya
sorulur; gitmiş ve tanınmayan yaprak önce bir commit ile çıkarılır.

### Anahtar paketleri

Her cihaz sunucuya tek kullanımlık paketler ve bir yedek (`last_resort`) paket
yükler. Paket cihazın kimlik anahtarıyla imzalıdır, sunucu sahtesini üretemez.
Sunucu tek kullanımlığı bir kez verir, bitince yedeği verir. Özel yarı,
yüklemeden önce diske yazılır. Yedek 30 günde bir yenilenir; bir önceki, yoldaki
davetler için saklanır.

### Commit sırası

Sunucu sohbet başına `{kuşak, dönem}` tutar. Commit "N. dönemin üstüne" gelir;
sunucunun dönemi hâlâ N ise kabul edilir ve dönem N+1 olur, değilse 409 döner.
Satır kilidi altında yapıldığından her dönemin tek kazananı vardır. Commit
kimliğini istemci üretir; aynı kimlikle yeniden gönderim aynı yanıtı alır.

İstemci: commit kur → bekleyen durumu diske yaz → gönder → kabul edilirse uygula →
diske yaz. 409'da bekleyeni atar, kaçırdığı commit'leri işler, gerekiyorsa yeniden
kurar. Kabul edilmeden hiçbir commit uygulanmaz.

Commit'ler de şifreli taşınır (`PrivateMessage`), ağaç Welcome'ın şifreli
kısmındadır. Sunucu içeriği değil, istemcinin bildirdiği cihaz listesini görür.

### Mesaj

Biçim: `mimir-e2ee:g1:{kuşak}:{dönem}:{base64}`. Sunucu dönemi eskiyse 409 döner,
istemci eşitleyip yeni dönemde yeniden şifreler: üye çıkarıldıktan sonra kabul
edilen hiçbir mesaj onun okuyabildiği dönemde değildir. İçeride gönderen, sohbet,
mesaj kimliği, tür ve saat yazar; sunucunun söylediğiyle uyuşmazsa mesaj
reddedilir. Gövde 128 baytın katına doldurulur.

Anahtar yeniden kullanılmasın diye ilerlemiş durum, şifreli metin ağa
çıkmadan diske yazılır. Arada çökerse o sıra numarası boşa gider.

Alıcı önce grubun dönemini sorar, sonra mesaj kuyruğunu boşaltır, en son o döneme
kadarki commit'leri uygular; kuyrukta daha yeni dönemin mesajı çıkarsa aradaki
commit'leri o anda alır. Böylece kuyruktaki mesaj okunmadan anahtarı silinmez.
Ek pay olarak üç eski dönemin anahtarı tutulur: gönderenin yeni cihazı onay
beklerken grup üç dönemden fazla ilerlerse bekleyen mesaj okunamaz olur.

Ayrılan kişinin ya da silinen cihazın yaprağı ağaçta durdukça sunucu mesajı
`rekey_required` ile geri çevirir: yazan önce onu çıkarmak zorundadır.

### Üyelik

| Olay | Nasıl |
|---|---|
| Kişi ekleme | Yönetici istemcisi, kişinin bütün etkin cihazlarını tek commit ile ekler. Sunucu üyelik satırını aynı işlemde yazar. |
| Kişi çıkarma | Aynı commit yolu; kişinin bütün yaprakları gider. |
| Ayrılma | Sunucu üyeliği bitirir, teslimi keser. Kalanlardan ilk yazan, yazmadan önce yaprakları çıkarır (MLS'te kimse kendini çıkaran commit kuramaz). |
| Yeni cihaz | Kişi zaten gruptaysa ve cihaz güvenilirse, önce kendi öteki cihazı, olmazsa ilk yazan üye ekler. |
| Kayıp cihaz | Rehberden silinince ilk yazan üye yaprağını çıkarır. |

**Sessiz üye olamaz.** İstemci, sunucunun üye listesine bakarak kişi eklemez;
kişi eklemek için kullanıcının açık eylemi gerekir (grubu kurarken seçmek de budur). Ekrandaki üye listesi MLS
ağacından gelir ve her değişiklik, onu imzalayan üyeyle birlikte gösterilir.
Dış commit ve tek başına öneri (`Proposal`) reddedilir; GroupInfo yayımlanmaz.

Sunucunun rol denetimi (yalnız yönetici ekler) sürer ama kriptografik değildir:
kötü niyetli bir üye sunucuyla anlaşırsa ekleme yapabilir. Bu, adıyla görünür.

### Yeni üye neyi okur

Yalnızca eklendikten sonrasını. Önceki mesajlar ona ne teslim edilir ne de
anahtarı verilir. Çıkarılan üye, çıkarılmadan önce teslim aldıklarını saklar.

### Çevrimdışı üye ve teslimde silme (ADR-025)

- Mesaj, bugünkü gibi bütün cihazlar alınca silinir (en çok 30 gün) ve yalnızca
  o an grupta olan cihazlara kuyruklanır.
- Commit'i herkes sırayla işlemek zorundadır. Bu yüzden gruptaki bütün cihazlar
  o dönemi geçtiğini bildirene kadar, en çok 90 gün durur; 90 gün görünmeyen
  cihaz zaten silinir. İçeriği sunucuya kapalıdır. Commit'i gönderen cihaz da
  ayrıca bildirir: yanıtı kaybolduysa kabul edildiğini o kayıttan öğrenir.
- Welcome, hedef cihaz alınca silinir. Cihaz, ayrıldığı ya da bulunduğu dönemden
  eski daveti kabul etmez; sunucu eskisini yeniden oynatarak grubu geri saramaz.

### Kopma ve durum kaybı

Commit'i işleyemeyen ya da durumunu yitiren cihaz sunucuya "yeniden katıl" der;
grup kaydından düşer. Başka bir üye tek commit ile eski yaprağı çıkarıp yenisini
ekler. Aradaki mesajlar o cihazda okunamaz ve öyle gösterilir.

Hiçbir cihaz grubu sürdüremiyorsa ya da yönetici isterse grup **yeni kuşakla**
baştan kurulur. İstemci daha yüksek kuşağı ancak grupta tanıdığı bir kişinin
güvenilir cihazından gelirse kabul eder ve bunu gösterir. Düz metne dönüş yoktur.

### Yeni grup baştan şifrelidir

Yeni istemcinin kurduğu her grup (Pomodoro odası dahil) şifreli açılır; ayrı bir adım yoktur.

1. İstemci grubun kimliğini kendisi seçer, niyetini (ad, seçilen kişiler) diske yazar
   ve `POST /api/conversations/encrypted` ile açar. Sunucu grubu **0. kuşakta**, yani
   anahtarı henüz kurulmamış ama şifreli olarak kaydeder: düz mesajı o andan sonra
   herkesten `encryption_required` ile geri çevirir. Aynı istek yinelenirse ikinci grup açılmaz.
2. İstemci hazır cihazlarla 1. kuşağı kurar. Kurulum yarıda kalırsa (ağ, kapanma)
   sıradaki eşitleme diskteki niyetten sürdürür. O zamana kadar gruba kimse yazamaz ve
   ekran "Grubun şifrelemesi kuruluyor" der.
3. Kuran cihaz hiç dönmezse grubun yöneticisi başka bir cihazından "Şifrelemeyi baştan
   kur" ile kurar.

**Hazır olmayan üye grubu durdurmaz.** Eski sürüm kullanan, hiç giriş yapmamış ya da
cihazı onay bekleyen kişi gruba alınır ama anahtarı almaz; ekranda adıyla "güncelleyince
katılacak" yazar. Hazır olunca yetkili bir üyenin istemcisi onu kendiliğinden ekler;
o sırada yazan olursa ekleme ilk mesajdan önce yapılır. Eklenmeden önceki mesajları okuyamaz.
Üyenin sonradan eklediği ikinci cihaz ve anahtarı düşen cihaz için de aynısı geçerlidir;
onları yöneticinin istemcisi ya da sahibinin gruptaki öbür cihazı ekler. Sunucu yalnızca
"bekleyen var" der; kimin ekleneceğine yine istemci, güvendiği cihaz listesine bakarak karar verir.

Bu, "sessiz üye olamaz" kuralını delmez. Beklenenlerin listesi sunucudan değil, kuranın
ekranda seçtiği kişilerden gelir; imzalı commit'in içinde, bütün üyelere taşınır. Bir üye
listeyi ilk kez gördüğü commit'ten alır, sonra yalnızca kısaltır: ne sunucu ne sonradan
gelen bir commit ona ad ekleyebilir. Kişi katılınca, gruptan çıkınca ya da çıkarılınca
listeden düşer; ekleme yine herkesin sohbetinde görünür. Kalan risk ilk tanışma riskidir:
hiç görülmemiş kişinin ilk cihazına, birebirdeki gibi, güvenilir (ADR-024).

Reddedilen yol: hazır olmayan varken grubu hiç kurmamak. Daha basitti, ama yayındaki
sürümler güncellenene kadar neredeyse hiçbir grup kurulamazdı.

Grup kurulduktan **sonra** eklenen kişi ise hazır olmalıdır; değilse adıyla söylenir ve eklenmez.

Eski istemcinin kurduğu grup eskisi gibi düz açılır, o istemci bozulmaz. Eski istemci
şifreli bir gruba alınırsa grubu görür, yazamaz ve okuyamaz; güncelleyince katılır.
Eski sunucuda yeni uç yoktur: istemci "sunucu henüz şifreli grup açamıyor" der ve
düz grup da açmaz.

### Düz gruptan geçiş

Önceden kurulmuş ya da eski istemcinin kurduğu gruplar içindir. Geri dönüşü olmadığından
kendiliğinden yapılmaz; hazır grupta sahibine ve yöneticisine sohbetin üstünde
"Şifrelemeyi aç" düğmesi çıkar.

1. Sunucu, bütün üyelerin bütün etkin cihazlarının anahtar paketi varsa grubu
   "hazır" gösterir; değilse kimi beklediğini söyler.
2. Hazır grubu sahibinin ya da yöneticisinin istemcisi şifreliye çevirir.
   İlk üye listesi sunucudan geldiği için kullanıcıya kimlerle kurulduğu gösterilir.
3. O andan sonra sunucu düz içeriği, istemci düz alıp vermeyi reddeder. İstemci
   bu bilgiyi kendi diskinde sabitler; sunucu geri alamaz.

Geçişe kadar grupta "uçtan uca şifreli değil" yazar. Eski mesajlar yeniden
şifrelenmez: sunucudan geçtikleri anda okunabilirlerdi, bu değişmez. Ekran metni:
"Bundan sonraki mesajlar uçtan uca şifreli. Önceki mesajlar şifresiz gönderildi."

Güncellenmemiş üye çevirmeyi engeller ve adıyla gösterilir; düz grupta yazmayı
ve okumayı sürdürür.

Fotoğrafın anahtarı mesaj gövdesindedir (ADR-031); şifreli grupta gövdeyle
birlikte şifrelenir, düz grupta sunucu onu görür.

## Sunucunun görmeye devam ettiği

- Grubun adı, üyeleri, rolleri, hangi cihazın ne zaman yazdığı, mesaj boyu
  (128 baytlık adımlarla), dönem sayısı, commit'i kimin yaptığı.
- **Pomodoro odası:** sayaç, koltuklar, hedef metni, oylar, odak kaydı düz durur.
  Sayacı sunucu yürüttüğü için bu adımda şifrelenmedi; hedef metni ileride
  grup anahtarıyla şifrelenebilir. Ekran bunu "şifreli" diye sunmamalıdır.
- **Grup araması:** sinyal zaten cihazdan cihaza Olm ile şifreli, ses/görüntü
  eşler arası. Sunucu kimin aramada olduğunu ve sessize aldığını görür.

## Bilinen sınırlar

- Sunucu commit saklayarak ya da ayrılan kişiyi bildirmeyerek grubu
  geciktirebilir; içeriği okuyamaz. Ayrılma bildirilmezse o kişi, biri fark edip
  çıkarana kadar anahtarı tutar; arayüz ağaçtaki üyeleri gösterdiğinden görünürdür.
- Sunucu iki cihaza farklı commit gösterip grubu bölebilir. Bölünen taraflar
  birbirinin mesajını çözemez; sızıntı değil, kesintidir.
- Şifreli grubun üyesi eski sürümlü yeni bir cihazla girerse o cihaz grubu
  okuyamaz ve yazamaz; güncelleyince ve sahibi onaylayınca eklenir.
- "Baştan kur", üye listesini sunucudan alır; bu yüzden kimlerle kurulduğu onaydan önce gösterilir.
- Çalışma belleğindeki anahtarlar silinirken üzeri yazılmaz.
- iOS ve Android ARM, OpenMLS'in "derlenir ama resmî desteklenmez" listesinde.

## Ölçüm

50 cihazlı grup, masaüstü işlemcisi, disk için şifreleme dahil:

| İş | Süre | Boy |
|---|---|---|
| Grubu kurma | 337 ms | commit 24 KB, davet 27 KB |
| Davetle katılma | 172 ms | |
| Mesaj yazma | 2,7 ms | kısa mesaj 472 B |
| Mesaj okuma | 5,8 ms | |
| Anahtar yenileme (kuruluştan hemen sonra) | 6,6 ms | commit 6,4 KB |
| Anahtar yenileme (herkes bir kez yeniledikten sonra) | 7,8 ms | commit 1,2 KB |
| Başkasının commit'ini uygulama | 13–17 ms | |

## Değerlendirilen seçenekler

- **Megolm:** daha basit; ama üye çıkınca herkes yeni anahtar dağıtır, üyelik
  imzalı değildir, gizliliği kırılan cihaz sonradan iyileşmez.
- **Her mesajı bütün cihazlara Olm ile şifrelemek:** 50 kişi × 3 cihazda mesaj
  başına 150 zarf; üyelik üzerinde anlaşma sağlamaz.
- **Dış commit ile kendi kendine katılma:** kurtarmayı hızlandırır, ama GroupInfo'yu
  sunucuya vermeyi ve üyesiz katılımı kabul etmeyi gerektirir.

## Dağıtım sırası

1. Sunucu (yalnızca ekleyen göç). Eski istemciler etkilenmez, hiçbir grup hazır değildir.
   Yeni istemci eski sunucuda da çalışır; var olan gruplar düz kalır, yeni grup kurulamaz.
2. İstemciler; anahtar paketi yükler ve şifreli grubu okur. Her platformda
   yayımlanan ilk MLS'li sürüm, o platformun en düşük şifreli grup sürümüdür.
   Paket yükleyen cihaz "hazır" sayıldığından hiçbir istemci, üyelik bildirimlerini
   ve şifreleme durumunu gösteren ekranlar olmadan yayımlanmaz. Akış üç istemcide
   de ortaktır (`crypto/src/group_flow.rs`); platforma yalnızca ağ, depo ve ekran kalır.
3. Yeni gruplar o anda şifreli açılır. Eski grup, bütün üyeleri güncellenince çevrilir;
   en düşük sürümü zorlamak gerekmez, ama geçişi hızlandırır.

Sunucu, şifreli grup varken (yani yeni istemciyle kurulan ilk gruptan sonra) eski sürüme döndürülmez: eski sunucu dönem
denetlemez ve düz mesajı kabul eder. İstemciler yine de düz yazmaz.
