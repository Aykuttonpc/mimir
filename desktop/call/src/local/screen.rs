use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use libwebrtc::desktop_capturer::{
    CaptureError, DesktopCaptureSourceType, DesktopCapturer, DesktopCapturerOptions, DesktopFrame,
};

use super::spawn;
use crate::engine::CANCELLED;
use crate::frame::{Frame, Raw};
use crate::media::{Guard, Shareable, Sink, Sources};

const PERIOD: Duration = Duration::from_millis(1000 / 15);
/// Sistem penceresinde seçim yapmak için tanınan süre.
const PICKING: Duration = Duration::from_secs(120);
const OPENING: Duration = Duration::from_secs(5);

fn wayland() -> bool {
    cfg!(target_os = "linux")
        && (std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland"))
}

fn capturer(kind: DesktopCaptureSourceType) -> Option<DesktopCapturer> {
    let mut options = DesktopCapturerOptions::new(kind);
    options.set_include_cursor(true);
    DesktopCapturer::new(options)
}

pub fn sources() -> Sources {
    if wayland() {
        return Sources {
            system: true,
            sources: Vec::new(),
        };
    }
    let mut sources = Vec::new();
    for (kind, name) in [
        (DesktopCaptureSourceType::Screen, "screen"),
        (DesktopCaptureSourceType::Window, "window"),
    ] {
        for source in capturer(kind)
            .map(|c| c.get_source_list())
            .unwrap_or_default()
        {
            if name == "window" && source.title().trim().is_empty() {
                continue;
            }
            sources.push(Shareable {
                id: format!("{name}:{}", source.id()),
                title: source.title(),
                kind: name,
            });
        }
    }
    Sources {
        system: false,
        sources,
    }
}

fn parse(id: &str) -> Option<(DesktopCaptureSourceType, u64)> {
    let (kind, number) = id.split_once(':')?;
    let kind = match kind {
        "screen" => DesktopCaptureSourceType::Screen,
        "window" => DesktopCaptureSourceType::Window,
        _ => return None,
    };
    Some((kind, number.parse().ok()?))
}

#[cfg(target_os = "linux")]
fn portal() -> Option<DesktopCapturer> {
    capturer(DesktopCaptureSourceType::Generic)
}

#[cfg(not(target_os = "linux"))]
fn portal() -> Option<DesktopCapturer> {
    None
}

pub fn start(id: Option<String>, sink: Sink) -> Result<Guard, String> {
    // Yakalayıcı tek iş parçacığında yaşamak zorunda.
    spawn("mimir-ekran", sink, move |wanted, say, sink| {
        run(id, wanted, say, sink)
    })
}

fn run(
    id: Option<String>,
    wanted: &dyn Fn() -> bool,
    say: &mut dyn FnMut(Result<(), String>),
    sink: &Sink,
) {
    let system = wayland();
    let opened = if system {
        portal().map(|c| (c, None))
    } else {
        id.as_deref().and_then(parse).and_then(|(kind, number)| {
            let capturer = capturer(kind)?;
            let source = capturer
                .get_source_list()
                .into_iter()
                .find(|s| s.id() == number)?;
            Some((capturer, Some(source)))
        })
    };
    let Some((mut capturer, source)) = opened else {
        return say(Err("screen_missing".to_owned()));
    };

    let (tx, rx) = channel();
    capturer.start_capture(source, move |result| {
        let _ = tx.send(result.map(|frame| convert(&frame)));
    });
    let deadline = Instant::now() + if system { PICKING } else { OPENING };
    let mut started = false;
    while wanted() {
        let begun = Instant::now();
        capturer.capture_frame();
        for result in rx.try_iter() {
            match result {
                Ok(Some(frame)) => {
                    if !started {
                        started = true;
                        say(Ok(()));
                    }
                    sink.push(frame);
                }
                Ok(None) | Err(CaptureError::Temporary) => {}
                Err(CaptureError::Permanent) => {
                    if !started {
                        say(Err(
                            if system { CANCELLED } else { "screen_lost" }.to_owned()
                        ));
                    }
                    return;
                }
            }
        }
        if !started && Instant::now() > deadline {
            return say(Err(
                if system { CANCELLED } else { "screen_silent" }.to_owned()
            ));
        }
        std::thread::sleep(PERIOD.saturating_sub(begun.elapsed()));
    }
}

fn convert(frame: &DesktopFrame) -> Option<Frame> {
    let (width, height) = (
        u32::try_from(frame.width()).ok()?,
        u32::try_from(frame.height()).ok()?,
    );
    Frame::from_raw(
        Raw::Bgra {
            stride: frame.stride(),
        },
        frame.data(),
        width,
        height,
    )
}
