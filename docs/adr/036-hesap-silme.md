# ADR-036 — Hesap silme

Durum: Uygulandı

## Karar

- Kişi hesabını uygulamadan, parolasını yazarak kendisi siler (`POST /api/me/delete`).
  Geri alınamaz.
- Hemen silinir: teslim edilmemiş mesajlar, fotoğraflar, profil resmi, cihaz anahtarları,
  oturumlar, bildirim adresleri, arkadaşlıklar, odak kayıtları, seviye, ders ve hedefler.
- Ad, e-posta ve parola özeti rastgele değerlerle değiştirilir. Satırın kendisi kalır:
  birebir sohbetin karşı tarafı ve grup anahtarının üyelik kaydı ona başvurur.
- Kişi gruplarından çıkar. Yönettiği grup sürer, yöneticilik başkasına geçer.
- Ortak panodaki kartlar grubundur, kalır; kişinin adı düşer.
- Son yönetici hesabını silemez; sunucu yönetilemez kalırdı.
- Silen cihaz yerel kaydını da siler. Öbür cihazların oturumu kapanır.

## Bilinen sınırlar

- Karşı tarafın cihazındaki mesajlar kalır.
- Yayın öncesi alınan son 20 veritabanı yedeğinde eski kayıt, yedekler dönene kadar durur.
