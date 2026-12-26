# Yol haritası

Durum: 2026-12-26. Adımlar sırayla yapılır.

## Kararlar

- Sunucu C# kalır; tamamı Rust'a çevrilmez.
- Rust, ortak şifreleme çekirdeğinde (`crypto/`) büyür ve bütün istemciler onu kullanır.
- Amaç teknik olarak zorlayıcı bir iş çıkarmak. Uygulama şimdilik kimseye verilmiyor,
  acele yok. Proje açık kaynak kalır.

## Adımlar

1. **Şifresiz gönderim açığını kapatmak.** Şifrelenemeyen birebir mesaj gönderilmez,
   kullanıcı uyarılır. Android 1.3.1'de yapıldı; iOS'ta birebir gönderim 2. adıma
   kadar kapalı. Ayrıntı: ADR-024.
2. **iOS'ta birebir şifreleme.** Swift ile sürer; Rust çekirdeği UniFFI ile bağlanır,
   şifreleme yeniden yazılmaz.
3. **Grup şifrelemesi.** ADR-024'teki Megolm yerine MLS. Açık karar: hazır OpenMLS
   kitaplığı mı, ratchet ağacını kendimiz yazmak mı.
4. **Masaüstü (Linux ve Windows).** Tauri, tek kod tabanı; çekirdeği doğrudan kullanır.
5. **Sunucusuz eşler arası iletim.** Tor ve merkezi sunucu yok; libp2p ile DHT ve NAT
   delme. Delinemezse bağlantı başka bir cihaz üzerinden aktarılır. İki cihaz aynı anda
   çevrimiçi değilse mesaj gitmez: gönderenin kuyruğunda "bekliyor" durur, karşı taraf
   gelince kendiliğinden gider. Kimse başkasının mesajını saklamaz.

## Açık konu

- **Üst veri.** Kimin kiminle ne zaman bağlandığının nasıl gizleneceği kararlaştırılmadı.
  Sunuculu düzen için tasarım ADR-026'da.
