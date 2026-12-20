# ADR-026 — Göndereni sunucudan gizleme

Durum: Tasarım (2026-12-21) — uygulanmadı

## Bağlam

ADR-025'ten sonra sunucuda kalıcı yazışma kaydı yok, ama mesaj kuyrukta
beklerken sunucu hâlâ gönderen, sohbet ve alıcıyı görüyor. Hedef: sunucu
yalnızca "şu alıcıya bir zarf var" bilsin.

## Tasarım

1. **Gönderen kimliği zarfın içine taşınır.** Bugün `SenderId` sunucu sütunu;
   yerine gönderen cihazın anahtarı ve kullanıcı kimliği Olm ile şifrelenen
   gövdeye girer. Alıcı, gövdedeki kimliği oturumun karşı anahtarıyla doğrular.
2. **Gönderim kimliksiz yapılır.** Mesaj gönderme ucu oturum belirteci yerine
   alıcının dağıttığı bir *teslim belirteci* ister (arkadaşlık kurulurken
   şifreli kanaldan verilir, alıcı dilediğinde yeniler). Sunucu belirtecin
   geçerli olduğunu görür, kimin kullandığını görmez. İstenmeyen mesajı ve
   seli bu belirteç sınırlar.
3. **Sohbet kimliği sunucudan kalkar.** Kuyruk satırı yalnızca alıcı ve zarf
   tutar; hangi sohbete ait olduğu gövdeden okunur. Sohbet listesi ve üyelik
   de cihaza taşınır.
4. **Okundu ve yazıyor bilgisi** aynı kanaldan şifreli zarf olarak gider.

## Önce bitmesi gerekenler

- Grup sohbetleri uçtan uca şifreli olmalı (Megolm, ADR-024 ikinci aşama);
  bugün gruplar düz metin ve yönlendirmeyi sunucu yapıyor.
- iOS istemcisi şifrelemeye geçmeli; düz metin gönderen istemci varken
  gönderen sütunu kaldırılamaz.
- Sohbet ve üyelik durumunun cihazlar arasında eşitlenmesi tasarlanmalı.

## Kapatamadığı açık

Sunucu bağlantının IP adresini ve zamanını görmeye devam eder; aynı anda
çevrimiçi olan iki hesap arasındaki trafik eşleştirilebilir. Bunu ancak
araya giren bir aktarıcı (Tor benzeri) ya da sahte trafik azaltır; kapsam dışı.
