use super::{spawn, Device};
use crate::media::{Guard, Sink};

/// Kameranın sunduğu bir çekim kipi.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mode {
    width: u32,
    height: u32,
    fps: u32,
    compressed: bool,
}

/// 720p ve 30 kareye en yakın kip; ucuz kameralar ham 720p'yi 10 kareyle verir, MJPEG o zaman kazanır.
fn cost(mode: &Mode) -> u32 {
    let size = mode.height.abs_diff(720) + if mode.height > 720 { 120 } else { 0 };
    size + 30u32.saturating_sub(mode.fps) * 24 + u32::from(mode.compressed) * 40
}

pub fn list() -> Vec<Device> {
    platform::list()
}

pub fn start(device: Option<String>, sink: Sink) -> Result<Guard, String> {
    spawn("mimir-kamera", sink, move |wanted, say, sink| platform::run(device, wanted, say, sink))
}

#[cfg(target_os = "linux")]
mod platform {
    use std::io::ErrorKind;
    use std::path::PathBuf;
    use std::time::Duration;

    use v4l::buffer::Type;
    use v4l::frameinterval::FrameIntervalEnum;
    use v4l::framesize::FrameSizeEnum;
    use v4l::io::mmap::Stream;
    use v4l::io::traits::CaptureStream;
    use v4l::video::capture::Parameters;
    use v4l::video::Capture;
    use v4l::{Format, FourCC};

    use super::{cost, Device, Mode};
    use crate::frame::{Frame, Raw};
    use crate::media::Sink;

    const FORMATS: [&[u8; 4]; 3] = [b"YUYV", b"NV12", b"MJPG"];
    /// Bu kadar süre kare gelmezse kamera kopmuş sayılır.
    const SILENT_TRIES: u32 = 10;

    pub fn list() -> Vec<Device> {
        let mut nodes: Vec<(u32, PathBuf)> = std::fs::read_dir("/dev")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let number = entry.file_name().to_str()?.strip_prefix("video")?.parse().ok()?;
                Some((number, entry.path()))
            })
            .collect();
        nodes.sort();
        nodes
            .into_iter()
            .filter(|(_, path)| v4l::Device::with_path(path).is_ok_and(|device| !modes(&device).is_empty()))
            .map(|(number, path)| {
                let name = std::fs::read_to_string(format!("/sys/class/video4linux/video{number}/name"));
                let id = path.to_string_lossy().into_owned();
                Device { name: name.map(|n| n.trim().to_owned()).unwrap_or_else(|_| id.clone()), id }
            })
            .collect()
    }

    fn modes(device: &v4l::Device) -> Vec<(FourCC, Mode)> {
        let mut modes = Vec::new();
        for format in device.enum_formats().unwrap_or_default() {
            let Some(code) = FORMATS.into_iter().find(|f| **f == format.fourcc.repr) else { continue };
            for size in device.enum_framesizes(format.fourcc).unwrap_or_default() {
                let (width, height) = match size.size {
                    FrameSizeEnum::Discrete(d) => (d.width, d.height),
                    FrameSizeEnum::Stepwise(s) => (1280.clamp(s.min_width, s.max_width), 720.clamp(s.min_height, s.max_height)),
                };
                let mut fps = 0;
                for interval in device.enum_frameintervals(format.fourcc, width, height).unwrap_or_default() {
                    let shortest = match interval.interval {
                        FrameIntervalEnum::Discrete(f) => f,
                        FrameIntervalEnum::Stepwise(s) => s.min,
                    };
                    fps = fps.max((shortest.denominator + shortest.numerator / 2) / shortest.numerator.max(1));
                }
                // Hız bildirmeyen sanal kameralar elenmesin.
                let fps = if fps == 0 { 30 } else { fps };
                modes.push((format.fourcc, Mode { width, height, fps, compressed: code == b"MJPG" }));
            }
        }
        modes
    }

    pub fn run(id: Option<String>, wanted: &dyn Fn() -> bool, say: &mut dyn FnMut(Result<(), String>), sink: &Sink) {
        let Some(id) = id.or_else(|| list().first().map(|d| d.id.clone())) else {
            return say(Err("camera_missing".to_owned()));
        };
        let device = match open(&id) {
            Ok(device) => device,
            Err(e) => return say(Err(e.to_string())),
        };
        let format = match device.format() {
            Ok(format) => format,
            Err(e) => return say(Err(e.to_string())),
        };
        let mut started = false;
        let mut silent = 0;
        // Zaman aşımından sonra akış yeniden kurulur: kuyruğa verilmiş tampon ikinci kez verilemez.
        while wanted() && silent < SILENT_TRIES {
            let Ok(mut stream) = Stream::with_buffers(&device, Type::VideoCapture, 4) else { break };
            stream.set_timeout(Duration::from_millis(500));
            while wanted() {
                match stream.next() {
                    Ok((data, meta)) => {
                        silent = 0;
                        let used = data.get(..meta.bytesused as usize).filter(|d| !d.is_empty()).unwrap_or(data);
                        let Some(frame) = decode(&format, used) else { continue };
                        if !started {
                            started = true;
                            say(Ok(()));
                        }
                        sink.push(frame);
                    }
                    Err(e) if e.kind() == ErrorKind::TimedOut => {
                        silent += 1;
                        break;
                    }
                    Err(e) => {
                        if !started {
                            say(Err(e.to_string()));
                        }
                        return;
                    }
                }
            }
        }
        if !started && wanted() {
            say(Err("camera_silent".to_owned()));
        }
    }

    fn open(path: &str) -> std::io::Result<v4l::Device> {
        let device = v4l::Device::with_path(path)?;
        let (fourcc, mode) = modes(&device)
            .into_iter()
            .min_by_key(|(_, mode)| cost(mode))
            .ok_or_else(|| std::io::Error::other("camera_format"))?;
        device.set_format(&Format::new(mode.width, mode.height, fourcc))?;
        // Hız ayarını desteklemeyen sürücü yine görüntü verir.
        let _ = device.set_params(&Parameters::with_fps(mode.fps.min(30)));
        Ok(device)
    }

    fn decode(format: &Format, data: &[u8]) -> Option<Frame> {
        let raw = match &format.fourcc.repr {
            b"YUYV" => Raw::Yuyv,
            b"NV12" => Raw::Nv12,
            b"MJPG" => Raw::Mjpeg,
            _ => return None,
        };
        Frame::from_raw(raw, data, format.width, format.height)
    }
}

#[cfg(windows)]
mod platform {
    use nokhwa::pixel_format::RgbFormat;
    use nokhwa::utils::{ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType};
    use nokhwa::Camera;

    use super::{cost, Device, Mode};
    use crate::frame::{Frame, Raw};
    use crate::media::Sink;

    const FORMATS: [FrameFormat; 3] = [FrameFormat::YUYV, FrameFormat::NV12, FrameFormat::MJPEG];

    pub fn list() -> Vec<Device> {
        nokhwa::query(ApiBackend::MediaFoundation)
            .unwrap_or_default()
            .into_iter()
            .map(|camera| {
                let name = camera.human_name();
                // Kalıcı kimlik sembolik bağlantıdır; sıra, aygıt takılınca kayar.
                let id = if camera.misc().is_empty() { name.clone() } else { camera.misc() };
                Device { id, name }
            })
            .collect()
    }

    fn open(id: Option<String>) -> Result<Camera, String> {
        let position = match id {
            None => 0,
            Some(id) => list().iter().position(|d| d.id == id).ok_or("camera_missing")?,
        };
        let any = RequestedFormat::new::<RgbFormat>(RequestedFormatType::None);
        let mut camera = Camera::new(CameraIndex::Index(position as u32), any).map_err(|e| e.to_string())?;
        let best = camera
            .compatible_camera_formats()
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|f| FORMATS.contains(&f.format()))
            .min_by_key(|f| {
                cost(&Mode {
                    width: f.width(),
                    height: f.height(),
                    fps: f.frame_rate(),
                    compressed: f.format() == FrameFormat::MJPEG,
                })
            })
            .ok_or("camera_format")?;
        let exact = RequestedFormat::with_formats(RequestedFormatType::Exact(best), &FORMATS);
        camera.set_camera_requset(exact).map_err(|e| e.to_string())?;
        camera.open_stream().map_err(|e| e.to_string())?;
        Ok(camera)
    }

    pub fn run(id: Option<String>, wanted: &dyn Fn() -> bool, say: &mut dyn FnMut(Result<(), String>), sink: &Sink) {
        let mut camera = match open(id) {
            Ok(camera) => camera,
            Err(e) => return say(Err(e)),
        };
        let format: CameraFormat = camera.camera_format();
        let mut started = false;
        while wanted() {
            match camera.frame_raw() {
                Ok(data) => {
                    let Some(frame) = decode(&format, &data) else { continue };
                    if !started {
                        started = true;
                        say(Ok(()));
                    }
                    sink.push(frame);
                }
                Err(e) => {
                    if !started {
                        say(Err(e.to_string()));
                    }
                    break;
                }
            }
        }
        let _ = camera.stop_stream();
    }

    fn decode(format: &CameraFormat, data: &[u8]) -> Option<Frame> {
        let raw = match format.format() {
            FrameFormat::YUYV => Raw::Yuyv,
            FrameFormat::NV12 => Raw::Nv12,
            FrameFormat::MJPEG => Raw::Mjpeg,
            _ => return None,
        };
        Frame::from_raw(raw, data, format.width(), format.height())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best(modes: &[Mode]) -> Mode {
        *modes.iter().min_by_key(|m| cost(m)).unwrap()
    }

    fn mode(width: u32, height: u32, fps: u32, compressed: bool) -> Mode {
        Mode { width, height, fps, compressed }
    }

    #[test]
    fn yavas_ham_goruntu_yerine_sikistirilmis_secilir() {
        let picked = best(&[mode(1280, 720, 10, false), mode(1280, 720, 30, true), mode(640, 480, 30, false)]);
        assert_eq!(picked, mode(1280, 720, 30, true));
    }

    #[test]
    fn ayni_kipte_ham_goruntu_one_gecer_ve_fazla_buyuk_kip_secilmez() {
        let picked = best(&[mode(1920, 1080, 30, false), mode(1280, 720, 30, true), mode(1280, 720, 30, false)]);
        assert_eq!(picked, mode(1280, 720, 30, false));
    }

    #[test]
    fn yalniz_dusuk_cozunurluk_varsa_o_kullanilir() {
        assert_eq!(best(&[mode(640, 480, 15, false), mode(320, 240, 15, false)]), mode(640, 480, 15, false));
    }
}
