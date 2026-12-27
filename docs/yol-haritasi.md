# Yol haritası

Durum: 2026-12-26. Sıradaki adım: 3.

## Kararlar

- Sunucu C# kalır; tamamı Rust'a çevrilmez.
- Rust, ortak şifreleme çekirdeğinde (`crypto/`) büyür ve bütün istemciler onu kullanır.
- Amaç teknik olarak zorlayıcı bir iş çıkarmak. Uygulama şimdilik kimseye verilmiyor,
  acele yok. Proje açık kaynak kalır.

## Adımlar

1. **Şifresiz gönderim açığını kapatmak.** Şifrelenemeyen birebir mesaj gönderilmez,
   kullanıcı uyarılır. Android 1.3.1'de yapıldı. Ayrıntı: ADR-024.
2. **iOS'ta birebir şifreleme.** 0.2.0'da yapıldı. Arayüz Swift; ağ, şifreleme ve kayıt
   masaüstüyle ortak çekirdekten (`desktop/core`) gelir, `desktop/ios` ona C yüzeyi açar.
   Anlık bildirim yok: mesajlar uygulama açıkken gelir.
3. **Grup şifrelemesi.** ADR-024'teki Megolm yerine MLS, hazır OpenMLS kitaplığıyla
   (ADR-028). Üç istemcide de var; yeni grup baştan şifrelidir, eskileri yöneticinin isteğiyle çevrilir.
4. **Masaüstü (Linux ve Windows).** Tauri, tek kod tabanı; çekirdeği doğrudan kullanır.
   İlk sürüm yapıldı: birebir metin, cihaz onayı, yönetim paneli. Arama, dosya ve sistem
   tepsisi yok; Windows paketi imzasız.
5. **Sunucusuz eşler arası iletim.** Tor ve merkezi sunucu yok; libp2p ile DHT ve NAT
   delme. Delinemezse bağlantı başka bir cihaz üzerinden aktarılır. İki cihaz aynı anda
   çevrimiçi değilse mesaj gitmez: gönderenin kuyruğunda "bekliyor" durur, karşı taraf
   gelince kendiliğinden gider. Kimse başkasının mesajını saklamaz.

## Açık konu

- **Üst veri.** Kimin kiminle ne zaman bağlandığının nasıl gizleneceği kararlaştırılmadı.
  Sunuculu düzen için tasarım ADR-026'da.
