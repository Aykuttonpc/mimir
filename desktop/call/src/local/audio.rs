use std::sync::{Arc, Mutex};

use libwebrtc::peer_connection_factory::native::PeerConnectionFactoryExt;
use libwebrtc::peer_connection_factory::PeerConnectionFactory;

use super::Device;
use crate::media::{Audio, Guard};

#[derive(Default)]
struct State {
    microphone: Option<String>,
    speaker: Option<String>,
    /// Yalnızca arama sürerken doludur.
    factory: Option<PeerConnectionFactory>,
    problem: Option<&'static str>,
}

#[derive(Default)]
pub struct Selection(Arc<Mutex<State>>);

struct Open {
    state: Arc<Mutex<State>>,
    factory: PeerConnectionFactory,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.state.lock().unwrap().factory = None;
        self.factory.set_adm_recording_enabled(false);
        self.factory.set_adm_playout_enabled(false);
        self.factory.release_platform_adm();
    }
}

impl Selection {
    pub fn open(&self, factory: &PeerConnectionFactory) -> Result<Audio, String> {
        let track = factory.create_device_audio_track("ses");
        if !factory.acquire_platform_adm() {
            // Ses sunucusu yoksa arama yine kurulur; görüntü ve ekran çalışır.
            self.0.lock().unwrap().problem = Some("sound_missing");
            return Ok(Audio { track, microphone: false, guard: Box::new(()) });
        }
        let mut state = self.0.lock().unwrap();
        // Seçilen aygıt sökülmüşse varsayılan kalır.
        if let Some(id) = &state.microphone {
            factory.set_recording_device_by_guid(id);
        }
        if let Some(id) = &state.speaker {
            factory.set_playout_device_by_guid(id);
        }
        let microphone = factory.recording_devices() > 0;
        let speaker = factory.playout_devices() > 0;
        factory.set_adm_recording_enabled(microphone);
        factory.set_adm_playout_enabled(speaker);
        state.problem = match (microphone, speaker) {
            (false, false) => Some("sound_missing"),
            (false, true) => Some("microphone_missing"),
            (true, false) => Some("speaker_missing"),
            // İzin verilmeyen mikrofon listede görünür ama hazırlanamaz. Kayıt başlamadan bırakılır.
            (true, true) => {
                let ready = factory.init_recording();
                factory.stop_recording();
                (!ready).then_some("microphone_blocked")
            }
        };
        state.factory = Some(factory.clone());
        let guard: Guard = Box::new(Open { state: self.0.clone(), factory: factory.clone() });
        Ok(Audio { track, microphone, guard })
    }

    pub fn problem(&self) -> Option<&'static str> {
        self.0.lock().unwrap().problem
    }

    pub fn list(&self) -> (Vec<Device>, Vec<Device>) {
        let current = self.0.lock().unwrap().factory.clone();
        let factory = current.unwrap_or_default();
        if !factory.acquire_platform_adm() {
            return Default::default();
        }
        let microphones = (0..factory.recording_devices().max(0) as u16)
            .map(|i| device(factory.recording_device_guid(i), factory.recording_device_name(i)));
        let speakers = (0..factory.playout_devices().max(0) as u16)
            .map(|i| device(factory.playout_device_guid(i), factory.playout_device_name(i)));
        let lists = (microphones.collect(), speakers.collect());
        factory.release_platform_adm();
        lists
    }

    pub fn choose_microphone(&self, id: Option<String>) -> bool {
        let mut state = self.0.lock().unwrap();
        state.microphone = id.clone();
        let Some(factory) = &state.factory else { return true };
        let active = factory.recording_is_initialized();
        factory.stop_recording();
        let chosen = match id {
            Some(id) => factory.set_recording_device_by_guid(&id),
            None => factory.set_recording_device(0),
        };
        chosen && (!active || (factory.init_recording() && factory.start_recording()))
    }

    pub fn choose_speaker(&self, id: Option<String>) -> bool {
        let mut state = self.0.lock().unwrap();
        state.speaker = id.clone();
        let Some(factory) = &state.factory else { return true };
        let active = factory.playout_is_initialized();
        factory.stop_playout();
        let chosen = match id {
            Some(id) => factory.set_playout_device_by_guid(&id),
            None => factory.set_playout_device(0),
        };
        chosen && (!active || (factory.init_playout() && factory.start_playout()))
    }
}

/// Linux'ta kimlik yerine sıra gelir; aygıt takılıp çıkınca kaydığı için ad kullanılır.
fn device(guid: String, name: String) -> Device {
    let id = if guid.is_empty() || guid.starts_with("index:") { name.clone() } else { guid };
    Device { id, name }
}
