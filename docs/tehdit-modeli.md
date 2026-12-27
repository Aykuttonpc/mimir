# Tehdit modeli

Durum: 2026-12-27. Birebir mesajı, arama sinyalini ve şifreli grubu anlatır.
Yeni grup baştan şifreli açılır. **Önceden ya da eski sürümle kurulmuş grup düzdür:**
yönetici çevirene kadar mesajlarını ve fotoğraflarını sunucu okuyabilir; sohbet ekranı
bunu yazar. Şifreli grubun sınırları ADR-028'dedir.

## Neyi koruyoruz

- Birebir mesajın içeriğini: yalnızca iki kişinin onaylı cihazları okur.
- Şifreli grubun mesajlarını (sonradan çevrildiyse çevrildikten sonrakileri): o an grupta olan onaylı cihazlar
  okur. Çıkarılan sonrakini, eklenen öncekini okuyamaz. Kimse gruba görünmeden giremez.
- Birebir ve şifreli grupta gönderilen fotoğrafı: ayrı bir anahtarla şifrelenir, anahtar mesajın içindedir (ADR-031).
- Mesajın kimden, hangi sohbete, hangi kimlikle yazıldığını: bunlar şifreli kısmın
  içindedir, alıcı sunucunun söylediğiyle karşılaştırır.
- Aramanın kurulum bilgisini. Ses ve görüntü cihazlar arasında şifrelidir.
- Cihazdaki geçmişi: diskte şifrelidir, anahtarı işletim sisteminin kasasındadır.

## Kime karşı

| Saldırgan | Yapamadığı | Hâlâ yapabildiği |
|---|---|---|
| Ağı dinleyen | İçeriği ya da kiminle yazışıldığını görmek (TLS) | Mimir kullanıldığını, zamanı ve veri miktarını görmek |
| Sunucuyu ele geçiren ya da işleten | Cihazları doğrulanmış iki kişinin birebir mesajını okumak, değiştirmek, başkasının ağzından yazmak, mesajı başka sohbete taşımak, düz metin göndertmek | Aşağıda ayrı başlıkta |
| Sunucu veritabanını çalan | Birebir içeriği okumak; özel anahtar orada yoktur | Üyelikleri, bekleyen zarfların kimden kime olduğunu ve boyunu, çevrilmemiş grupların bekleyen mesajlarını görmek |
| Kötü niyetli kişi ya da grup üyesi | Başkası adına yazmak, başkasının mesajını düzenlemek ya da silmek | Kendisine yazılanı saklamak, ekran görüntüsü almak, paylaşmak |
| Kilitli cihazı çalan | Kasadaki anahtar olmadan geçmişi açmak | İşletim sisteminin kilidini kırabilirse her şey |
| Açık cihazı ele geçiren | — | Her şeyi okumak ve sizin adınıza yazmak |

## Neyi korumuyoruz

**İlk tanışma.** Bir kişinin ilk görülen anahtarına güvenilir. Sunucu tam o anda araya
girerse bunu yalnızca güvenlik kodlarını yüz yüze ya da başka bir yoldan karşılaştırmak
ortaya çıkarır. Karşılaştırmadıysanız sunucuya güvenmiş olursunuz. Sonradan eklenen
cihaz ise kendiliğinden kabul edilmez; onaylanana kadar mesaj almaz.

Kendi hesabınızda bu istisna yoktur: ilk görülen cihaz da onay bekler. İki cihazda aynı
çıkan kodu karşılaştırmadan onaylarsanız sunucunun gösterdiği cihaza güvenmiş olursunuz.

Bu, grup kurulurken seçilip henüz cihazı olmayan kişi için de geçerlidir: ilk cihazı
belirince gruba kendiliğinden eklenir. Sunucu o anda sahte bir cihaz gösterirse grubun
o andan sonraki mesajlarını okuyabilir. Sunucu, kuranın seçmediği birini ekletemez.

**Üst veri.** Sunucu kimin kiminle, ne zaman, ne boyda yazdığını, arkadaş listesini,
fotoğraf gönderildiğini,
grup üyelerini, IP adresini ve çevrimiçi olma saatlerini görür (ADR-026).

**Pomodoro odası.** Sayaç, hedef metni, oylar ve odak kaydı, grup şifreli olsa da
sunucuda düz durur.

**Aramadaki kişiler.** Birebir aramada karşı tarafı, sohbette daha önce mesajlaşılan kişiyle;
şifreli grupta üyeyi, grubun doğrulanmış ağacıyla cihaz denetler. Düz grupta ve hiç
yazışılmamış birebir sohbette böyle bir dayanak yoktur: aramada kimlerin olduğunu sunucu söyler.

**Sunucunun engellemesi.** Sunucu mesajı iletmeyebilir, geciktirebilir, sırasını ve
görünen saatini değiştirebilir, silinmiş gösterebilir. İçerik uyduramaz, ama susturabilir.
Karşı tarafın bir mesajı hiç almadığını her zaman fark edemezsiniz.

**Kullanıcı adı.** Bir adın hangi hesaba ait olduğunu sunucu söyler. Doğru kişiyle
konuştuğunuzu yine güvenlik kodu gösterir.

**Tek kullanımlık anahtarların tükenmesi.** Sunucu yeni oturumları haftalık yedek
anahtarla kurdurabilir. O zaman, cihaz birkaç hafta içinde ele geçirilirse o oturumun
karşılık görmemiş ilk mesajları okunabilir. Karşı taraf cevap yazınca bu biter.

**Ele geçirilmiş cihaz.** Açık bir telefonu ya da kötü yazılım bulaşmış bilgisayarı
hiçbir şifreleme korumaz. Uygulama içinde ayrı parola yoktur. Cihazı listeden kaldırınca
oturumu kapanır, aynı anahtarla dönemez ve şifreli gruplardan çıkar. Ama cihazda o ana
kadar duran geçmiş okunabilir kalır ve parolayı bilen yeni bir cihazla girebilir; parola
da değiştirilmelidir. Oturumu açık her cihaz, hesabın öbür cihazlarını kaldırabilir:
açık bir telefonu ele geçiren sizi kendi cihazlarınızdan çıkarabilir.

**Kaldırma sunucuya dayanır.** Kaldırılan anahtarı reddeden sunucudur. Kötü niyetli
sunucu, kaldırılan cihazı ona daha önce güvenmiş kişilere yeniden gösterebilir; o kişiler
cihaza yine mesaj şifreler.

**Çalışma belleği.** Mimir'in kendi kodu, işi biten anahtarların ve metinlerin
bellekteki yerini özellikle temizlemez. Çalışan uygulamanın belleğini okuyan onları görür.

**Silme.** Mesajı silmek karşı tarafın cihazından da siler, ama karşı taraf onu daha önce
kopyalamış olabilir. Yerel veritabanı dosyasında silinen kaydın şifreli izi bir süre kalabilir.

**Yerel kayıttaki kimlikler.** Cihazdaki depoda mesaj metni şifrelidir; mesaj ve sohbet
kimlikleriyle saatler açıktır.

**Kuantum bilgisayar.** Bugün kaydedilen trafik ileride çözülebilir
(`docs/kuantum-ve-yedek.md`).

**Kaybolan geçmiş.** Yedek yoktur. Uygulamayı silen ya da cihazını kaybeden, geçmişini
kaybeder.

**Silinen hesap.** Hesap silinince sunucudaki kayıtları silinir, ama karşı tarafın
cihazındaki mesajlar kalır. Sunucudaki veritabanı yedeklerinde eski kayıt, yedekler
dönene kadar durur (ADR-036).

**Kodun kendisi.** Uygulamayı imzalayan ve dağıtan kişiye güvenirsiniz. Kötü niyetli bir
güncelleme her şeyi okuyabilir. PC ve Android güncellemesi yayın anahtarıyla imzalıdır,
sunucuyu ele geçiren sahtesini kurduramaz; ilk kurulumda bu koruma yoktur (ADR-035). Kod açıktır, ama indirilen paketin bu koddan çıktığı
bağımsız olarak doğrulanamaz.

## Anahtar değişince ne olur

Kendi hesabınızda yeni bir cihaz belirirse bütün cihazlarınızda şerit çıkar. Onaylayana
kadar o cihaz mesajlarınızın kopyasını almaz. Bu sırada karşınızdaki kişinin gördüğü
güvenlik kodu sizinkiyle tutmayabilir; önce kendi cihazınızı onaylayın ya da kaldırın.

Bilinen bir kişinin rehberinde yeni bir cihaz belirirse ona mesaj gitmez, ondan gelen
açılmaz ve arayüz onay ister. Kişinin eski bir cihazı yeni cihazı imzaladıysa onay
kendiliğinden verilir. Aynı cihazın kimliği değişmiş görünürse cihaz hiç kabul edilmez.

## Sınamalar

| Sınama | Ne arar |
|---|---|
| `crypto/tests/bozuk_girdi.rs` | Zarf, rehber, anahtar ve saklı durum çözücülerinde çökme ve yanlış kabul |
| `crypto/tests/karisik_sira.rs` | İki ve üç cihazın rastgele sıralı, tekrarlı, kayıplı yazışmasında yanlış metin |
| `desktop/core/tests/kotu_sunucu.rs` | Kötü niyetli sunucu ve kişi karşısında istemci; rastgele yanıt ve canlı olay |
| `api/tests/Mimir.Api.Tests/DeviceTests.cs` | Kaldırılan cihazın aynı anahtarla, yenilemeyle ya da eldeki belirteçle dönmesi; eşzamanlı kaldırma ve kayıt |
| `crypto/tests/photo.rs` | Bozulmuş, büyütülmüş ya da konum taşıyan fotoğraf |
| `desktop/core/tests/e2e.rs`, `foto.rs` | Gerçek sunucuyla uçtan uca akış ve sunucunun reddettikleri |

Uzun koşu: `PROPTEST_CASES=3000 cargo test --release`. Bulunan bozuk girdi
`crypto/tests/girdiler/` altına eklenir ve her koşuda yeniden denenir.
