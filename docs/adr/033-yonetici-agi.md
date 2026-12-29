# ADR-033 — Yönetici hesabı yalnızca VPN'den

Durum: Uygulandı

## Bağlam

Yönetici hesabı davet açar ve yeni kullanıcıları onaylar. Parolası çalınırsa
internetteki herkes bunu yapabilirdi.

## Karar

- `ADMIN_NETWORKS` izinli ağların virgülle ayrılmış listesidir. Boşsa kısıtlama
  yoktur; geçersiz değerde sunucu açılmaz.
- Bu ağların dışından yönetici girişi `403 vpn_required` alır. Parola doğru
  değilse yanıt herkesteki gibi `invalid_credentials` olur.
- Bütün `/api/admin` uçları aynı denetimden geçer; önceden açılmış oturum ya da
  çalınmış anahtar dışarıda yönetim yapamaz.
- `/grafana`, izinli ağdan geleni izleme panosuna (`ADMIN_MONITOR_URL`) yönlendirir;
  başkasına adresi söylemeden 403 döner. Panonun kendisi de yalnız VPN'den açılır.
- Önceden açılmış oturum dışarıda mesajlaşmayı sürdürür. Aksi hâlde VPN her
  kapandığında yönetici mesaj alamazdı.

## Kurulum

VPN sunucusu Mimir ile aynı makinedeyse VPN trafiği nginx'e Docker ağ geçidinin
adresiyle ulaşır; izinli ağ o adrestir. IPv6 ile yayın açılırsa Docker'ın vekili
dış trafiği de aynı adresle gösterir ve kilit aşılır: önce bu değer değişmelidir.

Ağ yeniden kurulup adres değişirse yönetici girişi kapanır. Çözüm sunucuda
`ADMIN_NETWORKS` değerini düzeltmektir.

## Bilinen sınırlar

- VPN'e bağlı her cihaz ve aynı Docker ağındaki öbür kapsayıcılar izinli görünür.
  Parola yine gerekir.
