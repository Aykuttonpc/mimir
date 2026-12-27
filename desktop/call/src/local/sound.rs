//! Bilgisayardan çıkan ses, Mimir'in kendi çaldıkları hariç: karşıdakiler kendi seslerini geri duymasın.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::media::SoundSink;

const STEP: Duration = Duration::from_millis(10);
/// Kaynağın saati bizimkinden hızlıysa gecikme birikmesin.
const MOST: usize = SoundSink::CHUNK * 20;

/// Bir programın bekleyen örnekleri. Parçalar düzensiz geldiği için çalmadan önce biraz biriktirilir.
struct Queue {
    samples: VecDeque<i16>,
    ready: bool,
    reserve: usize,
}

impl Default for Queue {
    fn default() -> Self {
        Self { samples: VecDeque::new(), ready: false, reserve: SoundSink::CHUNK * 2 }
    }
}

impl Queue {
    fn put(&mut self, bytes: &[u8]) {
        self.samples.extend(bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])));
        let extra = self.samples.len().saturating_sub(MOST);
        self.samples.drain(..extra);
    }

    fn mix_into(&mut self, out: &mut [i32]) {
        if !self.ready {
            self.ready = self.samples.len() >= self.reserve;
        } else if self.samples.len() < out.len() {
            self.ready = false;
            self.reserve = (self.reserve + SoundSink::CHUNK).min(SoundSink::CHUNK * 8);
        }
        if self.ready {
            for (out, sample) in out.iter_mut().zip(self.samples.drain(..SoundSink::CHUNK)) {
                *out += i32::from(sample);
            }
        }
    }
}

/// Çalan her programın kuyruğu; anahtar akışın ve çıkış aygıtının numarası.
type Queues = Mutex<BTreeMap<(u32, u32), Queue>>;

/// Ses yokken de sessizlik gönderilir; hat susup açılsaydı alıcı gecikmeyi yanlış öğrenirdi.
fn play(wanted: &dyn Fn() -> bool, sink: &SoundSink, queues: &Queues) {
    let mut next = Instant::now();
    while wanted() {
        let mut mixed = [0_i32; SoundSink::CHUNK];
        for queue in queues.lock().unwrap().values_mut() {
            queue.mix_into(&mut mixed);
        }
        sink.push(&mixed.map(|v| v.clamp(i16::MIN.into(), i16::MAX.into()) as i16));
        next += STEP;
        let now = Instant::now();
        // Bilgisayar uykudan döndüyse geçen süre topluca gönderilmez.
        if now.saturating_duration_since(next) > STEP * 20 {
            next = now;
        }
        std::thread::sleep(next.saturating_duration_since(now));
    }
}

pub use system::start;

#[cfg(target_os = "linux")]
mod system {
    use std::collections::{BTreeMap, BTreeSet};
    use std::io::BufReader;
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;
    use std::time::Duration;

    use pulseaudio::{protocol, Client, RecordStream};

    use super::super::spawn_with;
    use super::{play, Queues};
    use crate::media::{Guard, SoundSink};

    const LOOK: Duration = Duration::from_millis(250);
    const PATIENCE: Duration = Duration::from_secs(2);

    /// Her program ayrı kaydedilir: hoparlörün tamamı alınsaydı aramadakilerin sesi de giderdi.
    pub fn start(sink: SoundSink) -> Result<Guard, String> {
        let live = sink.clone();
        spawn_with("mimir-ekran-sesi", move || live.live(), || (), move |wanted, say| {
            let mut server = match Server::open() {
                Ok(server) => Some(server),
                Err(e) => return say(Err(e.to_string())),
            };
            say(Ok(()));
            let queues = Arc::<Queues>::default();
            std::thread::scope(|scope| {
                scope.spawn(|| play(wanted, &sink, &queues));
                while wanted() {
                    if !server.as_mut().is_some_and(|s| s.follow(&queues).is_ok()) {
                        // Ses sunucusu yeniden başlamış olabilir.
                        drop(server.take());
                        queues.lock().unwrap().clear();
                        server = Server::open().ok();
                    }
                    std::thread::sleep(LOOK);
                }
            });
        })
    }

    type Failure = Box<dyn std::error::Error>;

    struct Server {
        /// Kütüphanenin istemcisi çalan akışları listeleyemiyor; liste ayrı bağlantıdan sorulur.
        socket: BufReader<UnixStream>,
        version: u16,
        asked: u32,
        client: Client,
        runtime: tokio::runtime::Runtime,
        /// Açılamayanlar da durur ki her bakışta yeniden denenmesin.
        streams: BTreeMap<(u32, u32), Option<RecordStream>>,
        /// Ses sunucusunun modülleri; değer, programların bağlandığı kapı olup olmadığı.
        doors: BTreeMap<u32, bool>,
    }

    impl Server {
        fn open() -> Result<Self, Failure> {
            let path = pulseaudio::socket_path_from_env().ok_or("ses sunucusu yok")?;
            // PipeWire boş kimliği reddeder; aynı kullanıcı olduğumuz için içeriği önemsizdir.
            let cookie = pulseaudio::cookie_path_from_env().and_then(|path| std::fs::read(path).ok());
            let cookie = cookie.filter(|c| c.len() == 256).unwrap_or_else(|| vec![0; 256]);
            let client = Client::new_unix(c"Mimir", UnixStream::connect(&path)?, Some(&cookie))?;
            let socket = UnixStream::connect(path)?;
            socket.set_read_timeout(Some(PATIENCE))?;
            socket.set_write_timeout(Some(PATIENCE))?;
            let mut server = Self {
                socket: BufReader::new(socket),
                version: protocol::MAX_VERSION,
                asked: 0,
                client,
                runtime: tokio::runtime::Builder::new_current_thread().enable_time().build()?,
                streams: BTreeMap::new(),
                doors: BTreeMap::new(),
            };
            let auth = protocol::AuthParams { version: server.version, supports_shm: false, supports_memfd: false, cookie };
            let reply: protocol::AuthReply = server.ask(protocol::Command::Auth(auth))?;
            server.version = server.version.min(reply.version);
            let mut props = protocol::Props::new();
            props.set(protocol::Prop::ApplicationName, c"Mimir".to_owned());
            let _: protocol::SetClientNameReply = server.ask(protocol::Command::SetClientName(props))?;
            Ok(server)
        }

        fn ask<R: protocol::CommandReply>(&mut self, command: protocol::Command) -> Result<R, Failure> {
            self.asked = self.asked.wrapping_add(1);
            protocol::write_command_message(self.socket.get_mut(), self.asked, &command, self.version)?;
            Ok(protocol::read_reply_message(&mut self.socket, self.version)?.1)
        }

        /// PulseAudio programların akışını da bir modüle, bağlandıkları kapıya yazar; PipeWire yazmaz.
        fn door(&mut self, module: u32) -> bool {
            if let Some(door) = self.doors.get(&module) {
                return *door;
            }
            let info = self.ask::<protocol::ModuleInfo>(protocol::Command::GetModuleInfo(module));
            let door = info.is_ok_and(|info| info.name.to_string_lossy().contains("-protocol-"));
            self.doors.insert(module, door);
            door
        }

        /// Yeni başlayan programları kaydetmeye başlar, bitenleri bırakır.
        fn follow(&mut self, queues: &Arc<Queues>) -> Result<(), Failure> {
            let playing: protocol::SinkInputInfoList = self.ask(protocol::Command::GetSinkInputInfoList)?;
            let playing: BTreeSet<_> = playing
                .iter()
                // Ses sunucusunun kendi ara akışları zaten kaydedilen bir sesi ikinci kez verir.
                .filter(|input| !input.muted && input.owner_module_index.is_none_or(|module| self.door(module)))
                .filter(|input| !process(&input.props).is_some_and(ours))
                .map(|input| (input.index, input.sink_index))
                .collect();
            self.streams.retain(|key, _| playing.contains(key));
            queues.lock().unwrap().retain(|key, _| playing.contains(key));
            for key in playing {
                if !self.streams.contains_key(&key) {
                    queues.lock().unwrap().insert(key, Default::default());
                    let stream = self.record(key, queues.clone());
                    if let Err(e) = &stream {
                        eprintln!("arama: bir programın sesi alınamadı: {e}");
                    }
                    self.streams.insert(key, stream.ok());
                }
            }
            Ok(())
        }

        fn record(&self, key: (u32, u32), queues: Arc<Queues>) -> Result<RecordStream, Failure> {
            self.runtime.block_on(async {
                let open = async {
                    let monitor = self.client.sink_info(key.1).await?.monitor_source_index;
                    let params = protocol::RecordStreamParams {
                        sample_spec: protocol::SampleSpec {
                            format: protocol::SampleFormat::S16Le,
                            channels: 2,
                            sample_rate: 48_000,
                        },
                        channel_map: protocol::ChannelMap::stereo(),
                        source_index: monitor,
                        direct_on_input_index: Some(key.0),
                        buffer_attr: protocol::stream::BufferAttr { fragment_size: 1920, ..Default::default() },
                        flags: protocol::stream::StreamFlags { adjust_latency: true, ..Default::default() },
                        ..Default::default()
                    };
                    let put = move |bytes: &[u8]| {
                        if let Some(queue) = queues.lock().unwrap().get_mut(&key) {
                            queue.put(bytes);
                        }
                    };
                    self.client.create_record_stream(params, put).await
                };
                Ok(tokio::time::timeout(PATIENCE, open).await??)
            })
        }
    }

    fn process(props: &protocol::Props) -> Option<u32> {
        let text = std::str::from_utf8(props.get(protocol::Prop::ApplicationProcessId)?).ok()?;
        text.trim_end_matches('\0').parse().ok()
    }

    /// Pencereyi çizen alt süreç de Mimir'dir.
    fn ours(mut pid: u32) -> bool {
        for _ in 0..32 {
            if pid == std::process::id() {
                return true;
            }
            let Some(parent) = parent(pid).filter(|p| *p > 1) else { return false };
            pid = parent;
        }
        false
    }

    fn parent(pid: u32) -> Option<u32> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn own_and_child_processes_are_left_out() {
            let mut child = std::process::Command::new("sleep").arg("5").spawn().unwrap();
            assert!(ours(std::process::id()) && ours(child.id()));
            assert!(!ours(parent(std::process::id()).unwrap()) && !ours(1) && !ours(u32::MAX));
            child.kill().unwrap();
            child.wait().unwrap();
        }
    }
}

#[cfg(windows)]
mod system {
    use std::collections::VecDeque;
    use std::time::Duration;

    use wasapi::{AudioClient, Direction, SampleType, StreamMode, WasapiError, WaveFormat};

    use super::super::spawn_with;
    use super::{play, Queues};
    use crate::media::{Guard, SoundSink};

    const RETRY: Duration = Duration::from_millis(500);
    const KEY: (u32, u32) = (0, 0);

    /// Windows 10 2004'ten beri sistem, bir uygulama ve alt süreçleri hariç bütün sesi verebiliyor.
    pub fn start(sink: SoundSink) -> Result<Guard, String> {
        let live = sink.clone();
        spawn_with("mimir-ekran-sesi", move || live.live(), || (), move |wanted, say| {
            let _ = wasapi::initialize_mta();
            let queues = Queues::default();
            let mut opened = false;
            std::thread::scope(|scope| {
                while wanted() {
                    let result = capture(wanted, &queues, &mut || {
                        if !opened {
                            opened = true;
                            say(Ok(()));
                            scope.spawn(|| play(wanted, &sink, &queues));
                        }
                    });
                    match result {
                        Err(e) if !opened => return say(Err(e.to_string())),
                        Err(_) => std::thread::sleep(RETRY),
                        Ok(()) => {}
                    }
                }
            });
        })
    }

    fn capture(wanted: &dyn Fn() -> bool, queues: &Queues, opened: &mut dyn FnMut()) -> Result<(), WasapiError> {
        let mut client = AudioClient::new_application_loopback_client(std::process::id(), false)?;
        let format = WaveFormat::new(16, 16, SampleType::Int, 48_000, 2, None);
        let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 200_000 };
        client.initialize_client(&format, Direction::Capture, mode, None)?;
        let arrived = client.set_get_eventhandle()?;
        let reader = client.get_audiocaptureclient()?;
        client.start_stream()?;
        opened();
        let mut bytes = VecDeque::new();
        while wanted() {
            while reader.get_next_packet_size()?.unwrap_or(0) > 0 {
                reader.read_from_device_to_deque(&mut bytes)?;
            }
            queues.lock().unwrap().entry(KEY).or_default().put(bytes.make_contiguous());
            bytes.clear();
            // Hiçbir şey çalmıyorken haber gelmez; süre dolması hata değildir.
            let _ = arrived.wait_for_event(100);
        }
        client.stop_stream()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(value: i16, chunks: usize) -> Vec<u8> {
        value.to_le_bytes().repeat(SoundSink::CHUNK * chunks)
    }

    fn mix(queue: &mut Queue) -> i32 {
        let mut out = [0; SoundSink::CHUNK];
        queue.mix_into(&mut out);
        assert!(out.iter().all(|v| *v == out[0]));
        out[0]
    }

    #[test]
    fn waits_for_a_reserve_and_for_a_larger_one_after_running_dry() {
        let mut queue = Queue::default();
        queue.put(&bytes(7, 1));
        assert_eq!(mix(&mut queue), 0);
        queue.put(&bytes(7, 1));
        assert_eq!([mix(&mut queue), mix(&mut queue), mix(&mut queue)], [7, 7, 0]);
        queue.put(&bytes(7, 2));
        assert_eq!(mix(&mut queue), 0);
        queue.put(&bytes(7, 1));
        assert_eq!(mix(&mut queue), 7);
    }

    #[test]
    fn old_samples_are_dropped_when_the_source_runs_ahead() {
        let mut queue = Queue::default();
        queue.put(&bytes(1, 5));
        queue.put(&bytes(2, 20));
        assert_eq!((mix(&mut queue), queue.samples.len()), (2, MOST - SoundSink::CHUNK));
    }
}
