//! Gerçek mikrofon, hoparlör, kamera ve ekran. Sınamalar bunu kurmaz; yalnızca uygulama kurar.

mod audio;
mod camera;
mod screen;

use std::thread::JoinHandle;

use libwebrtc::peer_connection_factory::PeerConnectionFactory;
use serde::Serialize;

use crate::media::{Audio, Devices, Guard, Sink};

pub use screen::{sources, Sources};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DeviceList {
    pub microphones: Vec<Device>,
    pub speakers: Vec<Device>,
    pub cameras: Vec<Device>,
}

#[derive(Default)]
pub struct Local {
    audio: audio::Selection,
}

impl Local {
    /// Hiçbir aygıtı çalıştırmaz, yalnızca adlarını sorar.
    pub fn list(&self) -> DeviceList {
        let (microphones, speakers) = self.audio.list();
        DeviceList { microphones, speakers, cameras: camera::list() }
    }

    /// `None` sistemin varsayılanıdır. Süren aramada hemen geçerli olur.
    pub fn choose_microphone(&self, id: Option<String>) -> bool {
        self.audio.choose_microphone(id)
    }

    pub fn choose_speaker(&self, id: Option<String>) -> bool {
        self.audio.choose_speaker(id)
    }
}

impl Devices for Local {
    fn open_audio(&self, factory: &PeerConnectionFactory) -> Result<Audio, String> {
        self.audio.open(factory)
    }

    fn start_camera(&self, device: Option<String>, sink: Sink) -> Result<Guard, String> {
        camera::start(device, sink)
    }

    fn start_screen(&self, source: Option<String>, sink: Sink) -> Result<Guard, String> {
        screen::start(source, sink)
    }
}

/// Bırakılınca yakalama iş parçacığının aygıtı kapatmasını bekler.
struct Running {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// `body` ilk kareyi alınca ya da açamayınca bir kez haber verir; bu çağrı o habere kadar bekler.
fn spawn(
    name: &str,
    sink: Sink,
    body: impl FnOnce(&dyn Fn() -> bool, &mut dyn FnMut(Result<(), String>), &Sink) + Send + 'static,
) -> Result<Guard, String> {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (ready, opened) = std::sync::mpsc::channel();
    let flag = stop.clone();
    let thread = std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let wanted = || sink.live() && !flag.load(std::sync::atomic::Ordering::Acquire);
            let mut started = false;
            let mut say = |result: Result<(), String>| {
                started = result.is_ok();
                let _ = ready.send(result);
            };
            body(&wanted, &mut say, &sink);
            if started && wanted() {
                sink.ended();
            }
        })
        .map_err(|e| e.to_string())?;
    let running = Running { stop, thread: Some(thread) };
    // Kanal habersiz kapandıysa iş parçacığı açmadan bitmiştir.
    opened.recv().unwrap_or_else(|_| Err(crate::engine::CANCELLED.to_owned()))?;
    Ok(Box::new(running))
}
