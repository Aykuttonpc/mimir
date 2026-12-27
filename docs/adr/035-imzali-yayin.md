# ADR-035 — İmzalı PC güncellemesi ve dar yayın yetkisi

Durum: Uygulandı

## Bağlam

PC uygulaması yeni sürümü sunucudaki indirme sayfasından aldırıyordu; paketin kimden
geldiği denetlenmiyordu. Sunucuyu ele geçiren herkese sahte paket kurdurabilirdi.
Yayın akışları da sunucuya tam yetkili kabukla bağlanıyordu.

## Karar

**İmzalı güncelleme.**
- Paketler GitHub'daki yayın akışında imzalanır. Özel anahtar sunucuda bulunmaz.
- Uygulama paketi kendi indirir, içindeki açık anahtarla doğrular, sonra kurar. İmza
  tutmazsa kurmaz ve başka indirme yolu da göstermez.
- Sürüm numarası imzanın içindedir: eski ama gerçek bir paket yeni diye sunulamaz.
- Başka bir nedenle kurulamazsa sunucu yerine GitHub'daki sürümler sayfası açılır.

**Dar yayın yetkisi.**
- Yayın anahtarı sunucuda tek programı çalıştırabilir: `api/deployment/mimir-yayin`.
  Kabuk, dosya okuma, dosya kopyalama ve tünel kapalıdır.
- Program yalnız şunları yapar: `main`deki ve çalışandan yeni bir commit'i yayınlamak, belirli
  adlarla paket almak, sürüm numarası yazmak, eski paketleri silmek, sağlık sormak.
- Yayın akışı bu programı değiştiremez; root'a aittir ve elle kurulur.
- Anahtarlar GitHub'da `production` ortamındadır, yalnız `main` dalındaki işler okuyabilir.

## Kurulum

`mimir-yayin` değişince sunucuda elle kurulur; komut dosyanın başındadır. Dosyanın
depoda değişmesi tek başına bir şey değiştirmez.

Özel anahtarların yedeği depo ve sunucu dışında tutulur. PC imza anahtarı kaybolursa
kurulu uygulamalar yeni sürümü kabul etmez; herkes elle yeniden kurmak zorunda kalır.

## Bilinen sınırlar

- Koruma bu sürüm kurulduktan sonra başlar; bu sürüme geçiş eski yoldan olur.
- İlk kurulum korunmaz: indirme sayfasındaki dosyaya güvenilir. İmzalar (`.minisig`)
  GitHub sürümünde durur, isteyen `minisign` ile doğrular.
- `main`e kod koyabilen ya da GitHub hesabını ele geçiren gerçek imzalı paket üretebilir.
- Windows paketinde Microsoft'un tanıdığı imza yoktur, SmartScreen uyarısı sürer.
