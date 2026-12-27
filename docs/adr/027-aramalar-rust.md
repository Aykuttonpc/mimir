# ADR-027 — Grup aramaları Rust motorunda, kamera ve ekran paylaşımı

Durum: Kabul (2026-12-26)

## Bağlam

Grup araması webview içindeki WebRTC ile çalışıyordu. Linux'ta WebKitGTK'nin
WebRTC'si çoğu dağıtımda kapalı; ses bile açılmıyor. Kamera ve ekran paylaşımı
isteniyor. Hedef: medyayı webview'den çıkarmak, sunucuyu medyadan uzak tutmak.

## Motor

| | `libwebrtc` 0.5.2 (LiveKit) | `webrtc` 0.17 / 0.22-alpha | `str0m` 0.26 |
|---|---|---|---|
| Ne | Google libwebrtc'ye Rust bağı | Rust'ta protokol yığını | Rust'ta G/Ç'siz protokol yığını |
| Yankı, gürültü, kazanç | var (AEC3, NS, AGC) | yok | yok |
| Mikrofon, hoparlör | var (ALSA/PulseAudio, WASAPI) | yok | yok |
| Kodlayıcı | VP8, VP9, AV1, Opus; H264 | yok | yok |
| Bant genişliği uyarlaması | kodlayıcıya bağlı, hazır | kestirim var, kodlayıcıya bağlamak bize kalır | aynı |
| Ekran yakalama | X11, Wayland (portal + PipeWire), Windows | yok | yok |
| Lisans | Apache-2.0; içi BSD ve LGPL (ffmpeg) | MIT/Apache | MIT/Apache |
| Bedel | hazır kitaplık indirmesi 156 MB (Linux), 114 MB (Windows) | küçük | küçük |

**Seçim: `libwebrtc`.** Ötekilerde yankı giderme, ses aygıtı, video kodlayıcı ve
ekran yakalama ayrı ayrı bulunup birbirine bağlanmalıydı; aramanın kalitesini
belirleyen parçalar bunlar. Telefonlar da aynı libwebrtc'yi kendi yerel
paketinden kullanır, davranış ortaktır.

- Kasa hazır kitaplığı özet denetlemeden indiriyor. `desktop/webrtc.sh` sabit
  sürümü indirip SHA-256'sını doğrular, derleme `LK_CUSTOM_WEBRTC` ile onu kullanır.
- Linux derlemesi clang 21+ ister (kitaplığın kendi libc++'ı GCC ile uyumsuz).
- **Yalnızca VP8 ve Opus kullanılır.** Yazılımsal OpenH264 kaynaktan derlendiği
  için Cisco'nun patent ödemesi kapsamında değildir; H264 hiç teklif edilmez. Tek
  codec, dört platformda aynı sonucu verir.
- Kamera yakalama kasada yok: Linux'ta V4L2, Windows'ta Media Foundation.

## Topoloji ve sınırlar

Herkes herkese doğrudan bağlanır (mesh), gerekirse TURN üzerinden. Sunucuda medya
çözen ya da dağıtan parça (SFU) yoktur. Bedeli yükleme hızıdır, sınırlar bundan:

| | Sınır |
|---|---|
| Katılan | 8 |
| Aynı anda açık kamera | 4 |
| Aynı anda paylaşılan ekran | 1 |
| Küçük kamera | 320×180, 15 kare, 150 kbit/s |
| Büyük kamera | PC 1280×720, 30 kare, 1500 kbit/s · telefon 640×360, 20 kare, 500 kbit/s |
| Ekran | PC uzun kenar 1920, 15 kare, toplam 4000 kbit/s (kişi başı 300–2500) · telefon 1280, 10 kare, toplam 1200 |

Sayı sınırlarını sunucu uygular. Bozuk bir istemci sunucudan geçmeyen medyayı yine
gönderebilir; bu yüzden alıcı, sunucu listesinde olmayan görüntüyü göstermez.
Ekran paylaşımında darlıkta önce kare hızı düşer, çözünürlük korunur.

## Bağlantı kurma (v3)

Mesajlar bugünkü gibi ikili Olm oturumuyla şifrelenir; zarfın içinde
`{from, to, signal}` vardır ve sohbet ile iki oturum kimliği içeride denetlenir.
Sunucu DTLS parmak izini göremez, değiştiremez. Medya DTLS-SRTP'dir.

- `offer` / `answer`: `{type, v:3, sdp, n, state}`. Adaylar SDP'nin içinde gider,
  toplama en çok 2,5 sn. `n` teklifin kimliğidir, yanıt aynısını taşır.
- Teklif eden tam dört hat açar, sırası sabittir: 0 mikrofon, 1 kamera, 2 ekran, 3 ekranın
  sesi; hepsi iki yönlü. Alıcı hattı sırasından tanır. Kamera ve ekran `replaceTrack` ile açılıp
  kapanır, yeniden pazarlık yapılmaz.
- `state`: `{type, v:3, seq, muted, camera, screen, want:{camera, screen}}`. `want`,
  gönderenin karşıdan ne istediğidir (`none`/`small`/`large`, ekran için evet/hayır);
  istenmeyen görüntü kodlanmaz. `seq` artar, eskisi atılır.
- Sha-256 parmak izi olmayan, `a=crypto` taşıyan ya da bu dört hattı olmayan SDP reddedilir.
- `v:3` taşımayan mesaj yok sayılır; eski istemciyle konuşulmaz, kullanıcıya güncellemesi
  gerektiği söylenir.
- Çakışmada küçük oturum kimliğinin teklifi geçer. Ağ değişince yeni bağlantı kurulur.

## Sunucu

`PUT api/groups/{id}/call/{session}` gövdesi `{muted, camera, screen}`. Yer yoksa
409 `camera_full` ya da `screen_busy`; süre yine yenilenir. Oturum aramada değilse 404; gövdede
`{"error":"replaced"}` varsa aynı kişi başka cihazdan girmiştir ve istemci yeniden
katılmaz, yoksa cihazlar birbirini düşürüp durur. Katılımcı kaydına
`camera` ve `screen` eklendi. Durum bellektedir, veritabanı değişmez, kayıt tutulmaz.

- **Yeniden başlatma.** Liste kaybolursa istemciler bütün bağlantılarını kapatıp baştan
  katılır. Kapanan sunucu süren aramaların listesini (grup, kişi, oturum, kamera/ekran)
  sunucu anahtarıyla şifreleyip Redis'e bırakır; açılan sunucu okur ve siler, okunmazsa
  60 saniyede düşer. Çökmede devir olmaz, istemciler yeniden katılır.
- **Sıra.** Liste, tek kilit içinde ve beklenmeden gönderilir. İstemci listede olmayanın
  bağlantısını kestiği için eski liste yenisinin ardından gitmemelidir.
- **Kopuk alıcı.** Canlı bağlantısı olmayan katılanın sinyali en çok 15 saniye ve 32 mesaj
  bellekte bekler; iki oturumdan biri aramadan çıktıysa atılır.
- **Aktarma (TURN) bilgisi** 12 saat geçerlidir ve kullanıcı kimliği yerine takma ad taşır.

Açma: önce sunucudan yer istenir, sonra yakalama başlar, sonra `state` gönderilir.
Kapatma: yakalama hemen durur, haber arkadan gider. Yeniden katılınca kamera ve ekran
kapalı gelir: kullanıcının eylemi olmadan hiçbir yakalama başlamaz.

## Birebir arama

Arkadaşlar arasındaki arama aynı motoru ve aynı uçları kullanır; ayrı bir medya yolu yoktur.
Farkı çalması ve iki kişiyle bitmesidir.

- Arayan katılınca sunucu ötekine `CallRinging` yollar, uygulama kapalıysa uyandırma bildirimi
  gönderir. Bildirim kimin aradığını söylemez; istemci `GET api/call/ringing` ile sorar.
- `CallSettled` zili susturur: `answered`, `declined`, `cancelled`, `missed` (45 sn), `ended`.
  `answered` yalnızca arananın cihazlarına gider.
- Biten aramanın oturumu 404 `ended` alır ve yeniden katılmaz; yoksa karşı taraf yeniden çalardı.
- Sunucuya ulaşılamasa da istemci zili kendi süresiyle susturur.
- Android'in eski arama yolu uygulamadan kalktı. Sunucudaki karşılığı eski sürümler bitene kadar durur.
- iPhone, bildirim anahtarı kurulana kadar yalnızca uygulama açıkken çalar.

## Yayının sesi

- Paylaşan isterse bilgisayarından çıkan ses de gider; Mimir'in kendi çaldığı ses ayıklanır,
  yoksa izleyenler kendi seslerini geri duyar. Mikrofona karıştırılmaz: susturma, yankı
  giderme ve "konuşuyor" işareti ona dokunmaz.
- Bilgisayardan gider, her platformda duyulur. İki kanaldır, 96 kbit/s, dar hatta 48.
- Ses alınamazsa görüntü yine gider ve paylaşana söylenir. Telefonlar kendi ekran sesini
  henüz göndermez.

## Ortak kod

Arama kuralları (çakışma, yeniden deneme, liste uzlaştırma, SDP denetimi, `state`)
`crypto/src/call.rs` içinde, G/Ç'siz ve saati dışarıdan alan tek bir durum
makinesidir; PC, Android ve iPhone aynısını kullanır. Yakalama ve gösterme her
platformda yereldir. PC motoru `desktop/call` kasasındadır, Tauri'siz derlenir.

## Bilinen açıklar

- Bir görüntü her alıcı için ayrı kodlanır; kalabalık aramada işlemciyi bu belirler.
- Doğrudan bağlantıda iki taraf birbirinin IP adresini görür.
- İlk karşılaşmada anahtara güvenilir (ADR-024); güvenlik kodu karşılaştırılmadıysa
  kötü niyetli sunucu ilk tanışmada araya girebilir.
