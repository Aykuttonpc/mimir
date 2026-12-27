//! Gerçek mikrofon, hoparlör, kamera ve ekran. Sınamalar bunu kurmaz; yalnızca uygulama kurar.

mod audio;
mod camera;
mod screen;
mod sound;

use std::thread::JoinHandle;

use libwebrtc::peer_connection_factory::PeerConnectionFactory;

use crate::media::{Audio, Choice, Device, DeviceList, Devices, Guard, Sink, SoundSink, Sources};

#[derive(Default)]
pub struct Local {
    audio: audio::Selection,
}

impl Devices for Local {
    fn open_audio(&self, factory: &PeerConnectionFactory) -> Result<Audio, String> {
        self.audio.open(factory)
    }

    fn audio_problem(&self) -> Option<&'static str> {
        self.audio.problem()
    }

    fn start_camera(&self, device: Option<String>, sink: Sink) -> Result<Guard, String> {
        camera::start(device, sink)
    }

    fn start_screen(&self, source: Option<String>, sink: Sink) -> Result<Guard, String> {
        screen::start(source, sink)
    }

    fn start_sound(&self, sink: SoundSink) -> Result<Guard, String> {
        sound::start(sink)
    }

    fn list(&self) -> DeviceList {
        let (microphones, speakers) = self.audio.list();
        DeviceList {
            microphones,
            speakers,
            cameras: camera::list(),
        }
    }

    fn sources(&self) -> Sources {
        screen::sources()
    }

    fn choose(&self, choice: Choice, id: Option<String>) -> bool {
        match choice {
            Choice::Microphone => self.audio.choose_microphone(id),
            Choice::Speaker => self.audio.choose_speaker(id),
        }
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
    let (live, ended) = (sink.clone(), sink.clone());
    spawn_with(name, move || live.live(), move || ended.ended(), move |wanted, say| body(wanted, say, &sink))
}

fn spawn_with(
    name: &str,
    live: impl Fn() -> bool + Send + Sync + 'static,
    ended: impl Fn() + Send + 'static,
    body: impl FnOnce(&(dyn Fn() -> bool + Sync), &mut dyn FnMut(Result<(), String>)) + Send + 'static,
) -> Result<Guard, String> {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (ready, opened) = std::sync::mpsc::channel();
    let flag = stop.clone();
    let thread = std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let wanted = || live() && !flag.load(std::sync::atomic::Ordering::Acquire);
            let mut started = false;
            let mut say = |result: Result<(), String>| {
                started = result.is_ok();
                let _ = ready.send(result);
            };
            body(&wanted, &mut say);
            if started && wanted() {
                ended();
            }
        })
        .map_err(|e| e.to_string())?;
    let running = Running {
        stop,
        thread: Some(thread),
    };
    // Kanal habersiz kapandıysa iş parçacığı açmadan bitmiştir.
    opened
        .recv()
        .unwrap_or_else(|_| Err(crate::engine::CANCELLED.to_owned()))?;
    Ok(Box::new(running))
}
