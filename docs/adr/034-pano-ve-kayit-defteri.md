# ADR-034 — Grup panosu ve kayıt defteri

Durum: Uygulandı

## Bağlam

Kişisel ders listesi (ADR-030) gruba görünmüyor ve odada kolayca gözden
kaçıyordu. Grup kimin ne üzerinde çalıştığını, hangi işin geciktiğini ve geçmiş
oturumlarda kimin ne kadar kaldığını göremiyordu.

## Kurallar

| Konu | Kural |
|---|---|
| Kart | Odada en çok 300. Başlık en çok 120, not en çok 1000 karakter. Dolunca en eski biten kart silinir, açık işlere dokunulmaz. |
| Sütunlar | Bekleyen, Yapılacak, Yapılıyor, Bitti. |
| Kim değiştirir | Gruptaki herkes. Silmek kartı açana ve grup yöneticilerine açıktır. |
| Yeri | Pomodoro grubunda üç sekme var: Oda, Sohbet, Planlama. Pano Planlama sekmesindedir; oda ve arama orada da açık kalır. |
| Etiket | Kartta en çok 5, her biri en çok 24 karakter. Hazır etiketlerin yanına herkes kendininkini yazar; kullanılan etiket grubun listesindedir, hiçbir kartta kalmayınca düşer. Yazım farkı (matematik, MATEMATİK) aynı etikettir. |
| Süzgeç | Herkes, yalnız ben ya da seçilen kişi; ayrıca etiket. Varsayılan herkes ve bütün etiketlerdir. |
| Hedef sorusu | Odak başlayınca bir kez sorulur: panodan kart, yeni hedef ya da "Hedefim yok". Seçilen kart Yapılıyor'a geçer. |
| Puan | Sahibinin üzerinde en az 10 dakika odaklandığı kart bitince 10 puan. Kart başına bir kez, günde en çok 5 kart. |
| Bitirme tarihi | İsteğe bağlı. O gün Türkiye saatiyle 09.00'da, iş bitmediyse bir kez hatırlatılır. |
| Kayıt defteri | Ay ay oturumlar; kim ne kadar kaldı, ne kadar odaklandı, hangi kartları bitirdi. |

## Kararlar

- **Pano gruba, ders listesi kişiye aittir.** İkisi ayrı kalır; defterde ders
  adı ve ders süresi yer almaz.
- **Süreyi sunucu ölçer.** Kart puanı da yalnızca ölçülmüş odakla kazanılır.
  Tur sonu ile puan aynı işlemde yazılır; kartı geri açıp yeniden bitirmek ya da
  silip yeniden açmak ikinci kez puan vermez.
- **Tek hatırlatma gider.** Kart gönderimden önce işaretlenir: sunucu yarıda
  kalırsa hatırlatma eksik kalabilir, ama iki kez gitmez. Yeni tarih yeni
  hatırlatma demektir. Birkaç grupta işi olan kişiye tek posta gider.
- **Hatırlatma kartın sahibine gider;** sahipsiz kartta kartı açana. Gruptan
  ayrılana ve kapalı hesaba gönderilmez.
- **Oturum, birbirine 30 dakikadan yakın oturuşlardır.** Defterden önceki
  dönemden yalnızca odak kayıtları var; o oturumlar odak süresinden kurulur.

## Gizlilik

Kart başlığı, notu ve etiketleri uçtan uca şifreli **değildir**: sunucu süreyi karta yazmak,
hatırlatmak ve posta göndermek için okur. Kart başlığı e-postada açık metin
olarak geçer. Not ve etiket hiçbir bildirime ve postaya girmez. Sohbet mesajları bundan
etkilenmez.

## Uyumluluk

Göç yalnızca tablo ve boş geçilebilir sütun ekler. Eski istemci yeni alanları
görmez; hedefini eskisi gibi yazabilir.
