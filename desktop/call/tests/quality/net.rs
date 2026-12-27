//! Yalıtılmış sanal ağ: her katılan kendi ağ ad alanında, bozulma sanal kartlarda. Gerçek arayüzlere dokunulmaz.

use std::fs::File;
use std::os::fd::AsRawFd;
use std::process::{Child, Command, Stdio};

const INSIDE: &str = "MIMIR_KALITE_AG";
const CLONE_NEWNET: i32 = 0x4000_0000;

extern "C" {
    fn setns(fd: i32, kind: i32) -> i32;
}

/// Sınamayı kendi kullanıcı, ağ ve bağlama alanında yeniden başlatır. Dönüş: içeride miyiz.
pub fn enter(test: &str) -> bool {
    if std::env::var_os(INSIDE).is_some() {
        run("mount -t tmpfs tmpfs /run");
        run("ip link set lo up");
        // Aktarma sınamasında doğrudan yol açılmasın.
        std::fs::write("/proc/sys/net/ipv4/ip_forward", "0").unwrap();
        return true;
    }
    let status = Command::new("unshare")
        .args(["-Urnm", "--kill-child"])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", test, "--include-ignored", "--nocapture", "--test-threads=1"])
        .env(INSIDE, "1")
        .status()
        .expect("unshare bulunamadı (util-linux)");
    assert!(status.success(), "ölçüm başarısız ya da yetkisiz ağ ad alanı açılamıyor: {status}");
    false
}

#[track_caller]
pub fn run(command: &str) {
    let mut words = command.split_whitespace();
    let out = Command::new(words.next().unwrap()).args(words).output().unwrap();
    assert!(out.status.success(), "{command}: {}", String::from_utf8_lossy(&out.stderr));
}

/// Bu iş parçacığının ağ ad alanı.
pub fn here() -> String {
    std::fs::read_link("/proc/thread-self/ns/net").unwrap().to_string_lossy().into_owned()
}

/// Bir kişinin hattı. Sınır çıkışta (ev yüklemesi gibi), kayıp ve gecikme karşıdan gelende.
#[derive(Debug, Clone, Copy, Default)]
pub struct Line {
    pub up_kbit: u32,
    pub down_kbit: u32,
    pub delay_ms: u32,
    pub jitter_ms: u32,
    pub loss: f32,
    /// Kayıplar öbek öbek gelir; değer ortalama öbek uzunluğudur.
    pub burst: f32,
    pub cut: bool,
}

impl Line {
    fn netem(&self) -> String {
        let mut out = String::from("limit 2000");
        if self.delay_ms > 0 {
            out += &format!(" delay {}ms {}ms 25%", self.delay_ms, self.jitter_ms);
        }
        // Hız verilmezse titreşim paketlerin sırasını bozar; gerçek hatta sıra korunur, burada sahte yeniden gönderim doğardı.
        out += " rate 1gbit";
        if self.cut {
            out += " loss 100%";
        } else if self.burst > 0.0 {
            // Gilbert: r öbekten çıkma olasılığı, p öbeğe girme olasılığı.
            let leave = 100.0 / self.burst;
            let enter = leave * self.loss / (100.0 - self.loss);
            out += &format!(" loss gemodel {enter:.3}% {leave:.3}%");
        } else if self.loss > 0.0 {
            out += &format!(" loss {}%", self.loss);
        }
        out
    }
}

pub struct Place {
    pub index: usize,
    pub id: String,
}

/// `relay`: herkes ayrı ağda, aralarında yalnızca aktarma sunucusu var.
pub struct Net {
    pub places: Vec<Place>,
    relay: Option<Child>,
}

impl Net {
    pub fn new(people: usize, relay: bool) -> Self {
        run("mkdir -p /run/netns");
        run("ip link add br0 type bridge");
        run("ip link set br0 up");
        let mut net = Self { places: Vec::new(), relay: None };
        for index in 0..people {
            run(&format!("ip netns add p{index}"));
            run(&format!("ip -n p{index} link set lo up"));
            net.plug(index, "a", relay);
            let id = net.within(index, here);
            net.places.push(Place { index, id });
        }
        if relay {
            net.relay = Some(start_relay(people));
        }
        net
    }

    /// Yeni bir ağ kartı takar; ağ değiştirme sınamasında ikinci kart (b) olur.
    pub fn plug(&self, index: usize, card: &str, alone: bool) {
        let (out, own) = (format!("v{index}{card}"), format!("e{card}"));
        run(&format!("ip link add {out} type veth peer name {own} netns p{index}"));
        let subnet = if card == "a" { 1 } else { 2 };
        if alone {
            run(&format!("ip addr add 10.9.{}.1/24 dev {out}", 100 + index));
            run(&format!("ip -n p{index} addr add 10.9.{}.2/24 dev {own}", 100 + index));
        } else {
            run(&format!("ip link set {out} master br0"));
            run(&format!("ip -n p{index} addr add 10.9.{subnet}.{}/16 dev {own}", index + 1));
        }
        run(&format!("ip link set {out} up"));
        run(&format!("ip -n p{index} link set {own} up"));
        if alone {
            run(&format!("ip -n p{index} route add default via 10.9.{}.1", 100 + index));
        } else {
            self.lead_out(index, card);
        }
    }

    /// Motor ağ değişimini dışarı çıkan yolun adresinden anlar; yol olmadan hiçbir şey göremez.
    fn lead_out(&self, index: usize, card: &str) {
        let metric = if card == "a" { 100 } else { 200 };
        run(&format!("ip -n p{index} route add default dev e{card} metric {metric}"));
    }

    /// Kart kısa süre kapanıp aynı adresle döner.
    pub fn blink(&self, index: usize, away: std::time::Duration) {
        run(&format!("ip -n p{index} link set ea down"));
        std::thread::sleep(away);
        run(&format!("ip -n p{index} link set ea up"));
        self.lead_out(index, "a");
    }

    pub fn unplug(&self, index: usize, card: &str) {
        // Yalnızca kapatılsa çekirdek eski adresi öteki karttan sürdürürdü; gerçek geçişte adres de gider.
        run(&format!("ip -n p{index} link del e{card}"));
    }

    /// Hattı baştan kurar; süren bağlantılar kopmaz.
    pub fn shape(&self, index: usize, line: Line) {
        // 250 ms'lik kuyruk ev modemlerindeki şişkin tampona yakındır.
        let cap = |kbit: u32| format!("tbf rate {kbit}kbit burst 6000 latency 250ms");
        if line.up_kbit > 0 {
            run(&format!("tc -n p{index} qdisc replace dev ea root {}", cap(line.up_kbit)));
        } else {
            run(&format!("tc -n p{index} qdisc replace dev ea root pfifo limit 1000"));
        }
        run(&format!("tc qdisc replace dev v{index}a root handle 1: netem {}", line.netem()));
        if line.down_kbit > 0 {
            run(&format!("tc qdisc replace dev v{index}a parent 1:1 handle 2: {}", cap(line.down_kbit)));
        }
    }

    /// `work` o kişinin ağında çalışır; açtığı iş parçacıkları da orada kalır.
    pub fn within<T: Send>(&self, index: usize, work: impl FnOnce() -> T + Send) -> T {
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let space = File::open(format!("/run/netns/p{index}")).unwrap();
                    // SAFETY: açık bir ad alanı tanıtıcısı; yalnızca bu iş parçacığını etkiler.
                    assert_eq!(unsafe { setns(space.as_raw_fd(), CLONE_NEWNET) }, 0);
                    work()
                })
                .join()
                .unwrap()
        })
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        if let Some(mut relay) = self.relay.take() {
            let _ = relay.kill();
            let _ = relay.wait();
        }
        for place in &self.places {
            // Ad alanı gecikmeli ölür; kart elle silinmezse sonraki senaryonunkiyle çakışır.
            for card in ["a", "b"] {
                let _ = Command::new("ip").args(["link", "del", &format!("v{}{card}", place.index)]).stderr(Stdio::null()).status();
            }
            run(&format!("ip netns del p{}", place.index));
        }
        run("ip link del br0");
    }
}

pub const RELAY_USER: &str = "sinama";

/// Aktarma sunucusunun geçici parolası; yalnızca bu süreçte ve sanal ağda geçerli.
pub fn relay_secret() -> &'static str {
    static SECRET: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SECRET.get_or_init(|| uuid::Uuid::new_v4().simple().to_string())
}

/// `MIMIR_COTURN`: coturn imajının açılmış kök dizini.
pub fn relay_root() -> Option<String> {
    std::env::var("MIMIR_COTURN").ok()
}

fn start_relay(people: usize) -> Child {
    let root = relay_root().expect("MIMIR_COTURN verilmedi");
    let mut config = format!(
        "listening-port=3478\nlt-cred-mech\nuser={RELAY_USER}:{}\nrealm=sinama\nno-tls\nno-dtls\nno-cli\n\
         no-multicast-peers\nmin-port=49152\nmax-port={}\nlog-file=stdout\nsimple-log\npidfile=/run/t.pid\nuserdb=/run/t.db\n",
        relay_secret(),
        // Canlıdaki aralık 49 kapı; dar aralığı denemek için değiştirilebilir.
        std::env::var("MIMIR_COTURN_MAX").unwrap_or_else(|_| "49200".into()),
    );
    for index in 0..people {
        config += &format!("listening-ip=10.9.{0}.1\nrelay-ip=10.9.{0}.1\n", 100 + index);
    }
    std::fs::write("/run/turn.conf", config).unwrap();
    run(&format!("mount --bind /run {root}/run"));
    let child = Command::new("chroot")
        .args([&root, "/usr/bin/turnserver", "-c", "/run/turn.conf"])
        .stdout(File::create("/run/turn.log").unwrap())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    child
}
