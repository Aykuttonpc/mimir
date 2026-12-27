# ADR-024 — Uçtan uca şifreleme

Durum: Kabul edildi (2026-12-20)

## Bağlam

Mesajlar bugün sunucuda, sunucunun elindeki anahtarla şifreleniyor. Sunucuyu
ele geçiren ya da işleten kişi içeriği okuyabilir. Hedef: içeriği yalnızca
konuşmanın taraflarındaki cihazlar okuyabilsin; sunucu yalnızca şifreli
zarfı taşısın.

İstemciler Android (Kotlin), iOS (Swift) ve planlanan masaüstü (Tauri).
Şifreleme mantığının üç yerde ayrı ayrı yazılması hem pahalı hem tehlikeli.

## Karar

1. **Tek ortak çekirdek, Rust.** Depo kökündeki `crypto/` (`mimir-crypto`)
   bütün istemcilerin kullandığı tek şifreleme uygulamasıdır. Android ve
   iOS'a UniFFI ile bağlanır, Tauri doğrudan kullanır.
2. **Kendi kriptomuzu yazmıyoruz.** Çekirdek, bağımsız denetimden geçmiş
   `vodozemac` kitaplığını sarar:
   - Birebir sohbet: Olm (üçlü Diffie-Hellman ile oturum kurma + Double Ratchet).
   - Grup sohbeti: Megolm (gönderen anahtarı; anahtar üyelere birebir Olm
     oturumlarıyla dağıtılır). İkinci aşamada.
3. **Sunucunun işi anahtar rehberliği ve zarf taşımak.** Her cihaz kimlik
   anahtarlarını (Curve25519 + Ed25519) ve imzalı tek kullanımlık
   anahtarlarını sunucuya yükler; karşı taraf oturum kurarken bir tanesini
   alır. Sunucu özel anahtar görmez.
4. **Cihaz anahtarları cihazda kalır.** Hesap ve oturum durumu, platformun
   güvenli deposundaki (Android Keystore, iOS Keychain) 32 baytlık anahtarla
   şifrelenmiş olarak saklanır.
5. **Doğrulama.** Kullanıcılar birbirlerinin kimlik anahtarı parmak izini
   karşılaştırabilir; anahtar değişirse sohbet içinde uyarı gösterilir.
6. **Geçiş.** Eski mesajlar taşınmaz; geçiş sürümünde silinir ve sunucu
   anahtarlı şifreleme kaldırılır. Silme, kullanıcı onayıyla ayrıca yapılır.

## Değerlendirilen seçenekler

- **libsignal (X3DH/PQXDH + Double Ratchet).** Referans uygulama, kuantum
  sonrası oturum kurma var. AGPL lisanslı, crates.io'da yayımlanmıyor ve
  dış projeler için kararlı bir arayüz sözü vermiyor. Elendi.
- **MLS (OpenMLS).** Büyük gruplar için daha verimli; bizim ölçekte (küçük,
  davetli gruplar) getirdiği karmaşıklığa değmez. İleride yeniden bakılabilir.
- **Platform başına ayrı uygulama.** Üç ayrı kripto kodu, üç ayrı hata
  yüzeyi. Elendi.

## Sonuçlar

- Sunucu mesaj içeriğinde arama, içerikli bildirim önizlemesi ve içerik
  denetimi yapamaz; bildirimler "yeni mesaj" düzeyinde kalır.
- Yeni cihazda eski mesajlar görünmez (anahtar yedekleme ayrı bir iştir).
- Her cihaz ayrı kimliktir; bir kullanıcının birden çok cihazı olabilir (bkz. "Cihazlar
  ve güven").
- **Kuantum sonrası koruma yok.** Olm klasik eğri kullanır; "şimdi kaydet,
  sonra çöz" saldırısına karşı korumaz. `vodozemac` ya da eşdeğeri PQ oturum
  kurmayı desteklediğinde bu ADR güncellenecek.
- Sesli aramalar WebRTC'nin DTLS-SRTP'siyle uçtan uca; sinyalleşme de Olm
  oturumunda taşındığı için sunucu araya kendi anahtarını koyamaz.

## Aşamalar

1. `mimir-crypto` çekirdeği ve testleri.
2. Sunucuda anahtar rehberi uç noktaları.
3. UniFFI bağları; Android'de birebir sohbet.
4. iOS'ta birebir sohbet.
5. Gruplar (MLS; bkz. `docs/yol-haritasi.md`).
6. Eski mesajların silinmesi, sunucu anahtarlı şifrelemenin kaldırılması.

## 3. aşama notları (Android birebir sohbet)

- **Taşıma.** Şifreli mesaj, mevcut `content` alanında `mimir-e2ee:1:` önekiyle
  ve ardından gelen JSON zarfla (gönderen cihaz, hedef cihaz, tür, gövde)
  taşınır. Sunucu sözleşmesi değişmez; şifrelemeyi bilmeyen istemci bu metni
  olduğu gibi görür.
- **Düz gönderim yok (2026-12-26).** Birebir mesaj şifrelenemiyorsa gönderilmez ve
  kullanıcı uyarılır. Önceki sürümde karşı tarafın cihazı yoksa mesaj düz gidiyordu;
  sunucu, cihaz listesini boş göstererek bunu zorlayabiliyordu. iOS şifrelemeye
  geçene kadar birebir mesaj gönderemez, Android de iOS kullanıcısına gönderemez.
- **Sohbet türü.** Türü sunucu bildirir. Cihaz, birebir açtığı sohbeti hatırlar ve
  sonradan grup gösterilse de düz göndermez. Hiç açılmamış bir sohbetin türü için
  hâlâ sunucuya güvenilir; bu, gruplar şifrelenince kapanır.
- **Düz metin kaydı.** Olm bir mesajı bir kez çözer ve gönderen kendi mesajını
  çözemez; çözülen ve gönderilen metinler cihazda, Android Keystore ile
  korunan anahtarla şifreli tutulur. Uygulama silinirse eski şifreli mesajlar
  o cihazda bir daha açılamaz.
- **Yedek anahtar.** Tek kullanımlık anahtarlar tükendiğinde rehber imzalı yedek
  anahtarı verir; cihaz (Android, iOS ve masaüstü) bunu haftada bir yeniler.

## Cihazlar ve güven (Android 1.4.0, masaüstü)

- **Anahtar bağı.** Her cihaz, Curve25519 anahtarını Ed25519 kimliğiyle imzalar. İmzası
  tutmayan ya da kimliği sonradan değişen cihaz rehberden kabul edilmez.
- **İlk görüşte güven.** Başka bir kişinin ilk görülen cihazları sabitlenir. Sonradan eklenen
  cihaz ya güvenilen bir cihazı tarafından imzalanmış olmalı ya da karşı tarafça elle
  onaylanmalıdır. Onaylanmamış cihaza mesaj gitmez, ondan gelen mesaj ve arama açılmaz.
- **Kendi cihazlarım.** Kendi hesabımda ilk görülen başka cihaza güvenilmez; sunucu, yeni
  girilen telefona sahte bir "öbür cihaz" gösterip mesajların kopyasını alabilirdi. İki
  cihaz, iki kimlik anahtarından türetilen aynı kodu gösterir; aynıysa her birinde tek
  dokunuşla onaylanır. Bir cihaz onaylanınca onun daha önce onayladıkları da geçerli olur.
  Güncellemeden önce güvenilmiş cihazlar güvenilir kalır.
- **Onay bekleyen kendi cihazım** mesaj kopyası almaz ve üç istemcide de şeritle görünür.
  Böyle bir cihaz şifreli bir gruba başkası tarafından alınmışsa, karar verilene kadar o
  gruba buradan yazılamaz (başkasının onaysız cihazındaki kural, ADR-028).
- **Güvenlik kodu.** İki tarafta aynı çıkan kod, sohbet başlığındaki kilide dokununca
  görünür. Sunucunun ilk görüşmede araya girmediğini yalnızca bu karşılaştırma kanıtlar.
- **Kaldırılan cihaz.** Bkz. aşağıdaki bölüm. Parolayı bilen biri yeni bir anahtarla yine
  girebilir; o cihaz onay bekler. Kayıp cihazda parola da değiştirilmelidir.

## Kaldırılan cihaz geri dönemez

- **Anahtar kalıcı reddedilir.** Sunucu kaldırılan kimlik anahtarlarını `removed_devices`
  tablosunda tutar; ikisinden biri uyan kayıt `410 device_removed` alır. Kaldırma, kayıt ve
  onay hesabın satırını kilitleyerek sıraya girer, aynı anda gelen kayıt araya sızamaz.
  Kaldırılanlar cihaz sınırına sayılmaz.
- **Oturum cihaza bağlanır.** Her giriş bir oturum açar, numarası erişim belirtecinin
  içindedir. Oturum, cihaz anahtarını imzalı kaydettiğinde ona bağlanır; istemcinin
  bildirdiği `X-Device-Id` başlığına bakılmaz.
- **Kaldırınca** bağlı oturumların yenileme belirteci iptal edilir, eldeki erişim belirteci
  reddedilir, açık bağlantı ve bildirim kaydı düşer. Cihaz şifreli gruplardan çıkarılır ve
  grup anahtarı yenilenir; bunu kaldıran cihaz hemen, yetişemezse sıradaki yazan yapar.
- **Kaldırılan istemci** "Bu cihaz hesabından kaldırıldı" ekranını gösterir. Yerel geçmişi
  kendiliğinden silmez: aksi halde sunucu tek yanıtla herkesin geçmişini sildirebilirdi.
  Kullanıcı silmeyi seçince yeni anahtarla, onay bekleyen yeni bir cihaz olarak girer.
- **Kendi isteğiyle çıkan** istemci "kaldırıldın" uyarısı görmez; yeniden girişte yeni
  anahtar üretir.
- **Eski sürümler.** Oturum numarası taşımayan belirteç süresi dolana kadar (15 dakika)
  geçerlidir, ilk yenilemede numara alır. Hiç cihaz kaydı yapmayan oturum bağlanmamış
  kalır ve cihaz kaldırılınca kapanmaz; onu parola değişikliği kapatır. Kaldırılan eski
  sürüm ekranı bilmez: girişe döner ve güncellenene ya da verisi silinene kadar giremez.
- **Tek sunucu.** Kapanan oturum bellekte de tutulur; sunucu çoğaltılırsa anlık düşürme
  için ortak bir kanal gerekir.

## Zarf (sürüm 2)

- İçerik; tür, gönderen, alıcı, sohbet kimliği, mesaj kimliği ve saatle birlikte şifrelenir.
  Alıcı bunları sunucunun söylediğiyle karşılaştırır: sunucu bir mesajı başka sohbete,
  başka kişiye ya da yeni bir mesaja taşıyamaz, eski düzenlemeyi yeniymiş gibi sunamaz.
- Sunucu birebir sohbette şifresiz içeriği reddeder; istemci de gelen düz metni göstermez.

## Aramalar

- Teklif, cevap ve ağ adresleri aynı zarfla şifrelenir. Teklif iki dakika geçerlidir ve
  bir kez açılır.
- Google'a giden push yalnızca "arama var" der; kimin aradığını cihaz sunucudan öğrenir.
- Google'ın STUN sunucusu kullanılmaz.

## Sunucunun hâlâ yapabildikleri

- Mesajı ya da silme isteğini iletmemek, geciktirmek; mesaj silmek.
- Kimin kiminle, ne zaman ve ne büyüklükte yazıştığını görmek (ADR-026).
- Şifreliye çevrilmemiş grubun mesajlarını okumak (ADR-028).

Kime karşı neyin korunduğu ve korunmadığı: `docs/tehdit-modeli.md`.
