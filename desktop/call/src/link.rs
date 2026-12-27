//! Tek bir kişiyle kurulan WebRTC bağlantısı: hep aynı sırada dört hat (mikrofon, kamera, ekran, ekranın sesi).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use libwebrtc::audio_track::RtcAudioTrack;
use libwebrtc::media_stream_track::MediaStreamTrack;
use libwebrtc::peer_connection::{AnswerOptions, IceGatheringState, OfferOptions, PeerConnection, PeerConnectionState};
use libwebrtc::peer_connection_factory::{
    native::PeerConnectionFactoryExt, ContinualGatheringPolicy, IceServer, PeerConnectionFactory, RtcConfiguration,
};
use libwebrtc::rtp_parameters::DegradationPreference;
use libwebrtc::rtp_sender::{RtpSender, VideoEncoderBackend};
use libwebrtc::session_description::{SdpType, SessionDescription};
use libwebrtc::stats::RtcStats;
use libwebrtc::video_frame::{I420Buffer, VideoFrame, VideoRotation};
use libwebrtc::video_source::{native::NativeVideoSource, VideoResolution};
use libwebrtc::video_stream::native::NativeVideoStream;
use libwebrtc::{MediaType, RtcError};
use mimir_crypto::call::LinkState;
use serde_json::Value;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::fanout::Quality;
use crate::frame::Frame;
use crate::hub::{Hub, Kind};

/// Adres toplama bu süreden uzun sürerse eldekilerle yetinilir.
const GATHER_MAX: Duration = Duration::from_millis(2_500);

pub fn ice_servers(turn: &Value) -> Vec<IceServer> {
    let text = |name: &str| turn[name].as_str().unwrap_or_default().to_owned();
    let urls: Vec<String> =
        turn["urls"].as_array().into_iter().flatten().filter_map(|u| u.as_str().map(str::to_owned)).collect();
    if urls.is_empty() {
        return Vec::new();
    }
    vec![IceServer { urls, username: text("username"), password: text("credential") }]
}

struct Video {
    sender: RtpSender,
    source: NativeVideoSource,
    quality: Mutex<Option<Quality>>,
}

struct Sound {
    sender: RtpSender,
    bitrate: Mutex<Option<u64>>,
}

impl Sound {
    fn apply(&self, bitrate: Option<u64>) -> Result<(), RtcError> {
        let mut parameters = self.sender.parameters();
        for encoding in &mut parameters.encodings {
            encoding.active = bitrate.is_some();
            encoding.max_bitrate = bitrate.or(encoding.max_bitrate);
        }
        self.sender.set_parameters(parameters)
    }
}

pub struct Link {
    pub session: String,
    factory: PeerConnectionFactory,
    pub(crate) pc: PeerConnection,
    video: [Video; 2],
    sound: Sound,
    room: Mutex<Room>,
    resized: AtomicBool,
    candidates: Arc<Mutex<Vec<String>>>,
    gathered: watch::Receiver<bool>,
    readers: Mutex<Vec<JoinHandle<()>>>,
}

fn slot(kind: Kind) -> usize {
    match kind {
        Kind::Camera => 0,
        Kind::Screen => 1,
    }
}

impl Video {
    /// Kütüphane izi boşaltamıyor (boş iz çökertiyor); kapalı hat etkin olmayan kodlamayla susar.
    fn apply(&self, kind: Kind, quality: Option<Quality>) -> Result<(), RtcError> {
        let mut parameters = self.sender.parameters();
        parameters.set_degradation_preference(match kind {
            // Dengeli kip kareyi 10-15'e indirip orada bırakıyordu; hareket çözünürlükten önemli.
            Kind::Camera => DegradationPreference::MaintainFramerate,
            // Yazı okunur kalsın: bant daralınca kare sayısı düşer, çözünürlük değil.
            Kind::Screen => DegradationPreference::MaintainResolution,
        });
        for encoding in &mut parameters.encodings {
            encoding.active = quality.is_some();
            if let Some(quality) = quality {
                encoding.max_bitrate = Some(quality.bitrate);
                encoding.max_framerate = Some(quality.fps as f64);
            }
        }
        self.sender.set_parameters(parameters)
    }
}

impl Link {
    pub fn new(
        factory: &PeerConnectionFactory,
        servers: Vec<IceServer>,
        microphone: &RtcAudioTrack,
        sound: &RtcAudioTrack,
        session: String,
        states: mpsc::UnboundedSender<LinkState>,
    ) -> Result<Self, RtcError> {
        let mut config = RtcConfiguration::default();
        config.ice_servers = servers;
        config.continual_gathering_policy = ContinualGatheringPolicy::GatherOnce;
        let pc = factory.create_peer_connection(config)?;

        pc.on_connection_state_change(Some(Box::new(move |state| {
            let state = match state {
                PeerConnectionState::Connected => LinkState::Connected,
                PeerConnectionState::Disconnected => LinkState::Disconnected,
                PeerConnectionState::Failed => LinkState::Failed,
                _ => return,
            };
            let _ = states.send(state);
        })));
        let candidates: Arc<Mutex<Vec<String>>> = Arc::default();
        let found = candidates.clone();
        pc.on_ice_candidate(Some(Box::new(move |candidate| {
            // Bütün hatlar tek taşımada birleşir; ilk hattın adresleri hepsine yeter.
            if candidate.sdp_mline_index() == 0 {
                found.lock().unwrap().push(candidate.candidate());
            }
        })));
        let (done, gathered) = watch::channel(false);
        pc.on_ice_gathering_state_change(Some(Box::new(move |state| {
            if state == IceGatheringState::Complete {
                let _ = done.send(true);
            }
        })));

        // Aynı akıştaki ses, geciken görüntüyü bekler; ayrı akış sesi dar hatta serbest bırakır.
        // add_track, iki tarafta da hatların aynı sırayla eşleşmesini sağlar (JSEP 5.10).
        let audio = pc.add_track(MediaStreamTrack::Audio(microphone.clone()), &["voice"])?;
        let mut parameters = audio.parameters();
        for encoding in &mut parameters.encodings {
            encoding.max_bitrate = Some(32_000);
        }
        audio.set_parameters(parameters)?;
        let video = |kind: Kind| -> Result<Video, RtcError> {
            let size = VideoResolution { width: 320, height: 180 };
            let (label, source) = match kind {
                Kind::Camera => ("camera", NativeVideoSource::new_encoded(size)),
                Kind::Screen => ("screen", NativeVideoSource::new(size, true)),
            };
            // Kütüphane ilk kareye dek siyah kare üretir; iz bağlanmadan verilen kare bunu bitirir.
            let buffer = I420Buffer::new_black(320, 180);
            source.capture_frame(&VideoFrame { rotation: VideoRotation::VideoRotation0, timestamp_us: 1, frame_metadata: None, buffer });
            let track = factory.create_video_track(label, source.clone());
            let sender = pc.add_track(MediaStreamTrack::Video(track), &[label])?;
            sender.set_video_encoder_backend(VideoEncoderBackend::Software);
            let video = Video { sender, source, quality: Mutex::new(None) };
            video.apply(kind, None)?;
            Ok(video)
        };
        let video = [video(Kind::Camera)?, video(Kind::Screen)?];
        // Mikrofona karıştırılmaz: susturma, yankı giderme ve "konuşuyor" işareti ona dokunmasın.
        let sender = pc.add_track(MediaStreamTrack::Audio(sound.clone()), &["sound"])?;
        let sound = Sound { sender, bitrate: Mutex::new(None) };
        sound.apply(None)?;
        Ok(Self {
            session,
            factory: factory.clone(),
            pc,
            video,
            sound,
            room: Mutex::default(),
            resized: AtomicBool::new(false),
            candidates,
            gathered,
            readers: Mutex::default(),
        })
    }

    pub async fn offer(&self) -> Result<String, String> {
        self.only_our_codecs()?;
        let keep = OfferOptions { ice_restart: false, offer_to_receive_audio: None, offer_to_receive_video: None };
        let offer = self.pc.create_offer(keep).await.map_err(text)?;
        self.publish(offer).await
    }

    pub async fn answer(&self, offer: &str) -> Result<String, String> {
        let offer = SessionDescription::parse(offer, SdpType::Offer).map_err(|e| e.to_string())?;
        self.pc.set_remote_description(offer).await.map_err(text)?;
        self.only_our_codecs()?;
        let answer = self.pc.create_answer(AnswerOptions::default()).await.map_err(text)?;
        self.publish(answer).await
    }

    pub async fn accept(&self, answer: &str) -> Result<(), String> {
        let answer = SessionDescription::parse(answer, SdpType::Answer).map_err(|e| e.to_string())?;
        self.pc.set_remote_description(answer).await.map_err(text)
    }

    /// H.264 lisansı dağıtımı bağladığı için yalnızca VP8 konuşulur.
    fn only_our_codecs(&self) -> Result<(), String> {
        let transceivers = self.pc.transceivers();
        if transceivers.len() != 4 {
            return Err(format!("beklenmeyen hat sayısı: {}", transceivers.len()));
        }
        let mut codecs = self.factory.get_rtp_receiver_capabilities(MediaType::Video).codecs;
        codecs.retain(|c| matches!(c.mime_type.to_ascii_lowercase().as_str(), "video/vp8" | "video/rtx"));
        for transceiver in &transceivers[1..3] {
            transceiver.set_codec_preferences(codecs.clone()).map_err(text)?;
        }
        let mut codecs = self.factory.get_rtp_receiver_capabilities(MediaType::Audio).codecs;
        codecs.retain(|c| c.mime_type.eq_ignore_ascii_case("audio/opus"));
        transceivers[0].set_codec_preferences(codecs.clone()).map_err(text)?;
        transceivers[3].set_codec_preferences(codecs).map_err(text)
    }

    async fn publish(&self, description: SessionDescription) -> Result<String, String> {
        let sdp = stereo_sound(&description.to_string());
        let description = SessionDescription::parse(&sdp, description.sdp_type()).map_err(|e| e.to_string())?;
        self.pc.set_local_description(description).await.map_err(text)?;
        let mut gathered = self.gathered.clone();
        let _ = tokio::time::timeout(GATHER_MAX, gathered.wait_for(|done| *done)).await;
        Ok(with_candidates(&sdp, &self.candidates.lock().unwrap()))
    }

    /// Karşının görüntüsü ekrana en yeni kare olarak aktarılır.
    pub fn watch(&self, hub: Arc<Hub>) {
        let mut readers = self.readers.lock().unwrap();
        if !readers.is_empty() {
            return;
        }
        for (transceiver, kind) in self.pc.transceivers().iter().skip(1).zip([Kind::Camera, Kind::Screen]) {
            let Some(MediaStreamTrack::Video(track)) = transceiver.receiver().track() else { continue };
            let (hub, key) = (hub.clone(), (self.session.clone(), kind));
            readers.push(tokio::spawn(async move {
                let mut frames = NativeVideoStream::new(track);
                while let Some(frame) = frames.next().await {
                    if hub.shown(&key) {
                        if let Some(frame) = Frame::from_buffer(&*frame.buffer) {
                            hub.put(&key, frame);
                        }
                    }
                }
            }));
        }
    }

    /// Gönderilecek görüntüyü ayarlar; dönen kaynağa kare verilir. None ise hat susar.
    pub fn send(&self, kind: Kind, quality: Option<Quality>) -> Result<Option<(NativeVideoSource, Quality)>, RtcError> {
        let narrow = kind == Kind::Screen && !self.room.lock().unwrap().wide;
        let quality = quality.map(|quality| if narrow { quality.narrow() } else { quality });
        let video = &self.video[slot(kind)];
        let mut current = video.quality.lock().unwrap();
        if *current != quality {
            video.apply(kind, quality)?;
            *current = quality;
        }
        Ok(quality.map(|quality| (video.source.clone(), quality)))
    }

    /// Paylaşılan ekranın sesi; kapalıyken hat susar.
    pub fn send_sound(&self, on: bool) -> Result<(), RtcError> {
        let bitrate = on.then(|| if self.room.lock().unwrap().wide { 96_000 } else { 48_000 });
        let mut current = self.sound.bitrate.lock().unwrap();
        if *current != bitrate {
            self.sound.apply(bitrate)?;
            *current = bitrate;
        }
        Ok(())
    }

    pub async fn stats(&self) -> Vec<RtcStats> {
        let stats = self.pc.get_stats().await.unwrap_or_default();
        for entry in &stats {
            if let RtcStats::CandidatePair(s) = entry {
                if s.candidate_pair.nominated {
                    if self.room.lock().unwrap().measure(s.candidate_pair.available_outgoing_bitrate) {
                        self.resized.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
        stats
    }

    /// Son sorudan beri ekranın boyu değişmeli mi? Bant `stats` okunurken ölçülür.
    pub fn resized(&self) -> bool {
        self.resized.swap(false, Ordering::Relaxed)
    }

    pub fn close(&self) {
        for reader in self.readers.lock().unwrap().drain(..) {
            reader.abort();
        }
        self.pc.on_connection_state_change(None);
        self.pc.close();
    }
}

/// Ekranın tam boy gidip gidemeyeceği. Küçük başlanır: dar hatta büyük ilk kare hiç varamıyor.
#[derive(Default)]
struct Room {
    wide: bool,
    /// Bandın art arda bol ölçüldüğü sayı.
    ample: u32,
}

impl Room {
    /// Boy değişecekse true. Tahmin başta kısa süre şiştiği için büyümek 3 saniye (10 ölçüm) bolluk ister.
    fn measure(&mut self, available: f64) -> bool {
        if available <= 0.0 {
            return false;
        }
        self.ample = if available > 600_000.0 { self.ample + 1 } else { 0 };
        let wide = if self.wide { available >= 350_000.0 } else { self.ample >= 10 };
        std::mem::replace(&mut self.wide, wide) != wide
    }
}

fn text(error: RtcError) -> String {
    error.message
}

/// Opus iki kanalı ancak karşı taraf isterse gönderir; istek yalnızca ekran sesinin hattına yazılır.
fn stereo_sound(sdp: &str) -> String {
    let Some((at, _)) = sdp.match_indices("\r\nm=").nth(3) else { return sdp.to_owned() };
    let (rest, sound) = sdp.split_at(at + 2);
    let opus = sound.lines().find_map(|line| line.strip_prefix("a=rtpmap:")?.strip_suffix(" opus/48000/2"));
    let Some(opus) = opus else { return sdp.to_owned() };
    let format = format!("a=fmtp:{opus} ");
    let mut out = rest.to_owned();
    for line in sound.lines() {
        out.push_str(line);
        if line.starts_with(&format) && !line.contains("stereo=1") {
            out.push_str(";stereo=1;sprop-stereo=1");
        }
        out.push_str("\r\n");
    }
    out
}

/// Adresler tek seferde gönderildiği için ilk hattın sonuna eklenir.
fn with_candidates(sdp: &str, candidates: &[String]) -> String {
    let second = sdp.match_indices("\r\nm=").nth(1).map_or(sdp.len(), |(at, _)| at + 2);
    let mut out = String::with_capacity(sdp.len() + candidates.len() * 100);
    out.push_str(&sdp[..second]);
    for candidate in candidates {
        out.push_str(&format!("a={}\r\n", candidate.trim_start_matches("a=")));
    }
    out.push_str("a=end-of-candidates\r\n");
    out.push_str(&sdp[second..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_go_into_the_first_line_only() {
        let sdp = "v=0\r\nm=audio 9 A 1\r\na=mid:0\r\nm=video 9 A 2\r\na=mid:1\r\n";
        let out = with_candidates(sdp, &["candidate:1 1 udp 1 10.0.0.1 5 typ host".into()]);
        assert_eq!(
            out,
            "v=0\r\nm=audio 9 A 1\r\na=mid:0\r\na=candidate:1 1 udp 1 10.0.0.1 5 typ host\r\n\
             a=end-of-candidates\r\nm=video 9 A 2\r\na=mid:1\r\n"
        );
    }

    #[test]
    fn only_the_screen_sound_is_stereo() {
        let voice = "m=audio 9 A 111\r\na=rtpmap:111 opus/48000/2\r\na=fmtp:111 minptime=10\r\n";
        let sdp = format!("v=0\r\n{voice}m=video 9 A 96\r\nm=video 9 A 96\r\n{voice}");
        let out = stereo_sound(&sdp);
        assert_eq!(out, format!("{};stereo=1;sprop-stereo=1\r\n", sdp.trim_end()));
        assert_eq!(stereo_sound(&out), out);
        assert_eq!(stereo_sound(voice), voice);
    }

    #[test]
    fn screen_size_does_not_flap() {
        let mut room = Room::default();
        assert!((0..9).all(|_| !room.measure(900_000.0)) && !room.measure(500_000.0));
        assert!((0..9).all(|_| !room.measure(900_000.0)) && room.measure(900_000.0) && room.wide);
        assert!(!room.measure(500_000.0) && !room.measure(0.0) && room.wide);
        assert!(room.measure(200_000.0) && !room.wide);
    }

    #[test]
    fn missing_turn_answer_means_no_servers() {
        assert!(ice_servers(&Value::Null).is_empty());
        let turn = serde_json::json!({ "urls": ["turn:a:1"], "username": "u", "credential": "c" });
        assert_eq!(ice_servers(&turn)[0].password, "c");
    }
}
