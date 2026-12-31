#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod chime;
mod guncelle;
mod storage;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use mimir_call::local::Local;
use mimir_call::{Desk, Kind};
use mimir_client::background::{self, Update};
use mimir_client::{commands, Client};
use serde_json::{json, Value};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, UserAttentionType, WebviewWindow};
use tauri_plugin_notification::NotificationExt;

const SERVER: &str = "https://aykutonpc.com/mimir/";
const RELEASES: &str = "https://github.com/Aykuttonpc/mimir/releases?q=pc-v";

/// Yerel kayıt açılamadıysa pencere yine açılır ve nedenini gösterir.
struct Core(Result<Open, String>);

#[derive(Clone)]
struct Open {
    client: Arc<Client>,
    desk: Arc<Desk>,
}

fn opened(core: &Core) -> Result<Open, Value> {
    core.0
        .clone()
        .map_err(|reason| json!({ "code": "startup", "message": reason }))
}

#[tauri::command]
async fn call(core: State<'_, Core>, command: String, args: Value) -> Result<Value, Value> {
    let client = opened(&core)?.client;
    tauri::async_runtime::spawn_blocking(move || commands::dispatch(&client, &command, &args))
        .await
        .map_err(|e| json!({ "code": "other", "message": e.to_string() }))?
        .map_err(|e| commands::error_json(&e))
}

/// Aramanın komutları; ses ve görüntü Rust tarafında işlenir, pencere yalnızca gösterir.
#[tauri::command]
async fn voice(core: State<'_, Core>, command: String, args: Value) -> Result<Value, Value> {
    let desk = opened(&core)?.desk;
    tauri::async_runtime::spawn_blocking(move || desk.dispatch(&command, &args))
        .await
        .map_err(|e| json!({ "code": "other", "message": e.to_string() }))?
}

/// Sıradaki görüntü karesi, ham baytlar hâlinde. Boş yanıt: yeni kare yok.
#[tauri::command]
async fn frame(
    core: State<'_, Core>,
    session: String,
    kind: Kind,
    after: u32,
    width: u32,
    height: u32,
) -> Result<Response, Value> {
    let desk = opened(&core)?.desk;
    Ok(Response::new(
        desk.frame(session, kind, after, width, height).await,
    ))
}

#[tauri::command]
fn fullscreen(window: WebviewWindow, on: bool) -> Result<(), String> {
    window.set_fullscreen(on).map_err(|e| e.to_string())
}

/// Yalnızca açılamayan kayıt silinebilir; çalışan bir oturumun yolu çıkış yapmaktır.
#[tauri::command]
fn reset(app: AppHandle, core: State<'_, Core>) -> Result<(), String> {
    if core.0.is_err() {
        storage::erase(&app)?;
        app.restart();
    }
    Ok(())
}

#[tauri::command]
async fn update(app: AppHandle) -> Result<(), Value> {
    guncelle::install(app).await
}

/// Kendi sunucumuzun sayfası değil: ele geçirilmişse kullanıcıyı imzasız pakete yollardı.
#[tauri::command]
fn download() -> Result<(), String> {
    open::that_detached(RELEASES).map_err(|e| e.to_string())
}

/// Oynatıcı çalamazsa video tarayıcıda açılır; arayüz yalnızca video kimliğini verebilir.
#[tauri::command]
fn youtube(video: String, seconds: u32) -> Result<(), String> {
    let known = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'-';
    if video.len() != 11 || !video.bytes().all(known) {
        return Err("geçersiz video".into());
    }
    open::that_detached(format!("https://www.youtube.com/watch?v={video}&t={seconds}s")).map_err(|e| e.to_string())
}

/// Adresi arayüz vermez: çekirdek sunucudan alır ve iç ağ dışındakini eler.
#[tauri::command]
async fn monitor(core: State<'_, Core>) -> Result<(), Value> {
    let client = opened(&core)?.client;
    let url = tauri::async_runtime::spawn_blocking(move || client.monitor_url())
        .await
        .map_err(|e| json!({ "code": "other", "message": e.to_string() }))?
        .map_err(|e| commands::error_json(&e))?;
    let Some(url) = url else { return Ok(()) };
    open::that_detached(url)
        .map_err(|e| json!({ "code": "other", "message": e.to_string() }))
}

fn open_store(app: &AppHandle) -> Result<Open, String> {
    let store = Arc::new(storage::open(app)?);
    let server = std::env::var("MIMIR_SERVER").unwrap_or_else(|_| SERVER.to_owned());
    let client = Client::new(&server, store)
        .map(Arc::new)
        .map_err(|e| e.to_string())?;
    let handle = app.clone();
    let notify = move |state| {
        let _ = handle.emit("update", json!({ "type": "voice", "state": state }));
    };
    let desk =
        Desk::new(client.clone(), Arc::new(Local::default()), notify).map_err(|e| e.to_string())?;
    Ok(Open {
        client,
        desk: Arc::new(desk),
    })
}

/// `false`: bu sistemde sesi pencere kendisi çalar.
#[tauri::command]
async fn chime(focus: bool) -> bool {
    #[cfg(target_os = "linux")]
    return match tauri::async_runtime::spawn_blocking(move || chime::play(focus)).await {
        Ok(Ok(())) => true,
        Ok(Err(e)) => {
            eprintln!("{e}");
            false
        }
        Err(_) => false,
    };
    #[cfg(not(target_os = "linux"))]
    {
        let _ = focus;
        false
    }
}

fn on_update(app: &AppHandle, update: Update) {
    let received = matches!(update, Update::Changed { received, .. } if received > 0);
    let focused = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_focused().unwrap_or(false));
    if received && !focused {
        // İçerik ve gönderen yazılmaz: bildirimler kilit ekranında ve geçmişte görünür.
        let _ = app
            .notification()
            .builder()
            .title("Mimir")
            .body("Yeni mesaj")
            .show();
    }
    if let Update::Notice {
        title, text, held, ..
    } = &update
    {
        let body = if *held > 0 {
            format!("{text} Odaktayken {held} mesaj geldi.")
        } else {
            text.clone()
        };
        // Pencere öndeyken sayaç ve ses zaten haber verir; masaüstü bildirimi ekranı kapatmasın.
        if !focused {
            let _ = app.notification().builder().title(title).body(body).show();
        }
    }
    if matches!(&update, Update::Ringing { calls } if !calls.is_empty()) && !focused {
        let _ = app.notification().builder().title("Mimir").body("Seni arıyorlar").show();
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.request_user_attention(Some(UserAttentionType::Critical));
        }
    }
    let _ = app.emit("update", update);
}

// NVIDIA'nın video çözücüsü WebKit'in sayfa sürecini kilitliyor; ortak müzikte bütün pencere donuyordu.
#[cfg(target_os = "linux")]
fn avoid_nvidia_decoders() {
    const RANKS: &str = "GST_PLUGIN_FEATURE_RANK";
    let off = ["h264", "h264sl", "h265", "h265sl", "vp8", "vp8sl", "vp9", "vp9sl", "av1"]
        .map(|codec| format!("nv{codec}dec:NONE"))
        .join(",");
    let ranks = match std::env::var(RANKS) {
        Ok(own) if !own.is_empty() => format!("{off},{own}"),
        _ => off,
    };
    std::env::set_var(RANKS, ranks);
}

fn main() {
    #[cfg(target_os = "linux")]
    avoid_nvidia_decoders();
    tauri::Builder::default()
        // İki süreç aynı şifreleme durumunu ilerletirse mesajlar çözülemez hâle gelir.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let core = open_store(app.handle());
            if let Ok(Open { client, desk }) = core.clone() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    background::run(&client, &AtomicBool::new(false), |update| {
                        desk.on_update(&update);
                        on_update(&handle, update)
                    })
                });
            }
            app.manage(Core(core));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            call, voice, frame, fullscreen, reset, update, download, monitor, chime, youtube
        ])
        .build(tauri::generate_context!())
        .expect("pencere açılamadı")
        .run(|app, event| {
            if let (RunEvent::Exit, Some(Core(Ok(open)))) =
                (event, app.try_state::<Core>().as_deref())
            {
                open.desk.close();
            }
        });
}
