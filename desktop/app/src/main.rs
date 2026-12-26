#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod chime;
mod storage;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use mimir_client::background::{self, Update};
use mimir_client::{commands, Client};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

const SERVER: &str = "https://aykutonpc.com/mimir/";
const DOWNLOADS: &str = "https://aykutonpc.com/mimir/app/";

/// Yerel kayıt açılamadıysa pencere yine açılır ve nedenini gösterir.
struct Core(Result<Arc<Client>, String>);

#[tauri::command]
async fn call(core: State<'_, Core>, command: String, args: Value) -> Result<Value, Value> {
    let client = match &core.0 {
        Ok(client) => client.clone(),
        Err(reason) => return Err(json!({ "code": "startup", "message": reason })),
    };
    tauri::async_runtime::spawn_blocking(move || commands::dispatch(&client, &command, &args))
        .await
        .map_err(|e| json!({ "code": "other", "message": e.to_string() }))?
        .map_err(|e| commands::error_json(&e))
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

/// Adres sunucudan alınmaz; yanıt değişse bile tarayıcı yalnızca kendi indirme sayfamızı açar.
#[tauri::command]
fn download() -> Result<(), String> {
    open::that_detached(DOWNLOADS).map_err(|e| e.to_string())
}

fn open_store(app: &AppHandle) -> Result<Arc<Client>, String> {
    let store = Arc::new(storage::open(app)?);
    let server = std::env::var("MIMIR_SERVER").unwrap_or_else(|_| SERVER.to_owned());
    Client::new(&server, store).map(Arc::new).map_err(|e| e.to_string())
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
    let focused = app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false));
    if received && !focused {
        // İçerik ve gönderen yazılmaz: bildirimler kilit ekranında ve geçmişte görünür.
        let _ = app.notification().builder().title("Mimir").body("Yeni mesaj").show();
    }
    if let Update::Notice { title, text, held, .. } = &update {
        let body = if *held > 0 { format!("{text} Odaktayken {held} mesaj geldi.") } else { text.clone() };
        // Pencere öndeyken sayaç ve ses zaten haber verir; masaüstü bildirimi ekranı kapatmasın.
        if !focused {
            let _ = app.notification().builder().title(title).body(body).show();
        }
    }
    let _ = app.emit("update", update);
}

fn main() {
    tauri::Builder::default()
        // İki süreç aynı şifreleme durumunu ilerletirse mesajlar çözülemez hâle gelir.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let core = open_store(app.handle());
            if let Ok(client) = core.clone() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    background::run(&client, &AtomicBool::new(false), |update| on_update(&handle, update))
                });
            }
            app.manage(Core(core));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call, reset, download, chime])
        .run(tauri::generate_context!())
        .expect("pencere açılamadı");
}
