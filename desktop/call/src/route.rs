use std::net::{IpAddr, UdpSocket};

/// Bilgisayarın dışarı çıkarken kullandığı adres; değişince ağ değişmiştir.
pub struct Route(Option<IpAddr>);

impl Route {
    pub fn new() -> Self {
        Self(outbound())
    }

    pub fn moved(&mut self) -> bool {
        self.see(outbound())
    }

    /// Kısa kopmada adres aynı kalırsa bağlantı kendiliğinden döner, yenilenmez.
    fn see(&mut self, now: Option<IpAddr>) -> bool {
        let moved = now.is_some() && self.0.is_some() && now != self.0;
        self.0 = now.or(self.0);
        moved
    }
}

/// UDP'de connect paket göndermez, yalnızca yolu seçtirir; hedefler belgelere ayrılmış adreslerdir.
fn outbound() -> Option<IpAddr> {
    let via = |own: &str, far: &str| {
        let socket = UdpSocket::bind(own).ok()?;
        socket.connect(far).ok()?;
        Some(socket.local_addr().ok()?.ip())
    };
    via("0.0.0.0:0", "192.0.2.1:9").or_else(|| via("[::]:0", "[2001:db8::1]:9"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yalniz_yeni_adres_ag_degisimi_sayilir() {
        let ip = |last| Some(IpAddr::from([10, 0, 0, last]));
        let mut route = Route(None);
        assert!(!route.see(ip(1)), "ağ yokken başlayan aramanın ilk adresi değişim değildir");
        assert!(!route.see(ip(1)));
        assert!(!route.see(None), "ağ yokken yenilemek boşunadır");
        assert!(!route.see(ip(1)), "aynı adresle dönüş");
        assert!(!route.see(None));
        assert!(route.see(ip(2)));
        assert!(!route.see(ip(2)));
    }
}
