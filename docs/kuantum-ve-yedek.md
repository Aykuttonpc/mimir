# Kuantum sonrası anahtar ve anahtar yedeği: öneri

Durum: öneri (2026-12-27). Karar verilmedi, kod yazılmadı.

## Kuantum sonrası anahtar anlaşması

**Sorun.** Olm eğri tabanlıdır. Bugünkü zarfları kaydeden biri, yeterince güçlü bir
kuantum bilgisayar çıkarsa ilk anahtar anlaşmasını çözüp mesajları okuyabilir. Sunucu
teslimde sildiği için (ADR-025) bunu yapacak kişinin zarfları önceden biriktirmesi gerekir.

**Seçenekler.**

- *vodozemac'ı beklemek.* Kitaplığın bakımını yapan ekip PQXDH'yi (Signal'in eğri ile
  ML-KEM'i birleştiren anlaşması) önceliği yaptığını Aralık 2026'da duyurdu; tarih vermedi.
- *Kendimiz bağlamak.* vodozemac 0.12, dışarıda kurulmuş anahtarla oturum açtıran
  `low-level-api` özelliğini sunuyor. ML-KEM'i buna bağlamak kendi el sıkışmamızı
  tasarlamak demektir; denetlenmemiş kripto yazmama kuralına aykırıdır.
- *Gruplarda X-Wing.* OpenMLS'in melez takımı (`MLS_256_XWING_…`, 0x004D) var, ama
  kayıtlı bir standart değil ve seçilen kripto sağlayıcısında ayrıca doğrulanmalı.

**Öneri.** Şimdi yapma, vodozemac'ı bekle. Çıktığında: yeni zarf sürümü (`mimir-e2ee:3:`)
ve cihaz kaydında isteğe bağlı ML-KEM anahtarı eklenir; iki taraf da destekliyorsa yeni
oturum onunla kurulur, eskiler sürüm 2'de kalır. Bir kez sürüm 3 desteklediği görülen
cihaz için sürüm 2'ye dönülmez; yoksa sunucu anahtarı gizleyip düşürebilir. Anahtar,
cihaz kimliğiyle imzalanır. Kimlik doğrulama eğride kalır; bu, bugünün kaydını değil
yalnızca gelecekteki canlı araya girmeyi etkiler. Altı ayda bir yeniden bakılsın.

## Anahtar ve geçmiş yedeği

**Sorun.** Tek cihazını kaybeden geçmişini kaybeder. Yedek ise yeni bir saldırı
yüzeyidir: sunucuda duran, parolayla korunan bir kopya, veritabanını çalanın çevrimdışı
deneyebileceği tek şey olur.

**Öneri.**

1. *Önce cihazdan cihaza aktarma.* Eski cihaz ekrandaki kodla yeni cihazı onaylar ve
   geçmişi şifreli kanaldan bir kez yollar. Sunucuda kalıcı kopya yoktur; cihaz onayı
   zaten var. Telefon değiştirme durumunu çözer, kaybolan telefonu çözmez.
2. *Sonra, isteyene, kurtarma anahtarlı yedek.* Uygulama 256 bitlik rastgele bir anahtar
   üretir ve kullanıcı onu yazıp saklar. Dosya kullanıcının seçtiği yere yazılır.
   Kullanıcının uydurduğu parola kabul edilmez; hesap parolası hiçbir zaman kullanılmaz.
3. *Yalnızca mesaj geçmişi yedeklenir.* Olm hesabı ve oturumları yedeklenmez: geri
   yüklenen eski oturum hem ileri gizliliği bozar hem de karşı tarafla uyumsuz kalır.
   Yeni cihaz yeni kimlik alır ve onaylanır.

Yedek varsayılan olarak kapalı kalmalı ve açılırken şu söylenmelidir: "Bu dosyayı ve
anahtarı ele geçiren, geçmişinizi okur; anahtarı kaybederseniz kimse geri getiremez."
