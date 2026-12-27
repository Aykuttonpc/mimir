//! iPhone uygulamasının bağlandığı C yüzeyi (`include/MimirCore.h`).

use std::ffi::{c_char, CStr, CString};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use mimir_client::{background, commands, Client, Store};
use serde_json::{json, Value};

pub struct MimirCore(Arc<Client>);

fn text(value: String) -> *mut c_char {
    CString::new(value.replace('\0', "")).unwrap_or_default().into_raw()
}

unsafe fn read<'a>(value: *const c_char) -> &'a str {
    CStr::from_ptr(value).to_str().unwrap_or_default()
}

/// # Safety
/// Metinler geçerli C metni, `key` 32 bayt, `out` yazılabilir olmalı.
#[no_mangle]
pub unsafe extern "C" fn mimir_open(
    server: *const c_char,
    path: *const c_char,
    key: *const u8,
    on_update: extern "C" fn(*const c_char),
    out: *mut *mut MimirCore,
) -> *mut c_char {
    let key: [u8; 32] = std::slice::from_raw_parts(key, 32).try_into().unwrap();
    let opened = Store::open(Path::new(read(path)), key).and_then(|store| Client::new(read(server), Arc::new(store)));
    let client = match opened {
        Ok(client) => Arc::new(client),
        Err(e) => return text(e.to_string()),
    };
    let listener = client.clone();
    std::thread::spawn(move || {
        background::run(&listener, &AtomicBool::new(false), |update| {
            if let Some(json) = serde_json::to_string(&update).ok().and_then(|s| CString::new(s).ok()) {
                on_update(json.as_ptr());
            }
        })
    });
    *out = Box::into_raw(Box::new(MimirCore(client)));
    std::ptr::null_mut()
}

/// # Safety
/// `core` mimir_open'dan gelmeli, metinler geçerli C metni olmalı.
#[no_mangle]
pub unsafe extern "C" fn mimir_call(core: *const MimirCore, command: *const c_char, args: *const c_char) -> *mut c_char {
    let Some(core) = core.as_ref() else {
        return text(json!({ "error": { "code": "startup", "message": "Kayıt açılmadı." } }).to_string());
    };
    let args: Value = serde_json::from_str(read(args)).unwrap_or(Value::Null);
    let reply = match commands::dispatch(&core.0, read(command), &args) {
        Ok(value) => json!({ "ok": value }),
        Err(e) => json!({ "error": commands::error_json(&e) }),
    };
    text(reply.to_string())
}

/// # Safety
/// `value` bu kitaplıktan gelmiş ve daha önce bırakılmamış olmalı.
#[no_mangle]
pub unsafe extern "C" fn mimir_free(value: *mut c_char) {
    if !value.is_null() {
        drop(CString::from_raw(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" fn ignore(_: *const c_char) {}

    #[test]
    fn acar_cagirir_ve_acilis_hatasini_bildirir() {
        let path = std::env::temp_dir().join(format!("mimir-ios-{}.db", std::process::id()));
        let c = |s: &str| CString::new(s).unwrap();
        let (server, file) = (c("http://127.0.0.1:9/"), c(path.to_str().unwrap()));
        let mut core = std::ptr::null_mut();
        unsafe {
            assert!(mimir_open(server.as_ptr(), file.as_ptr(), [1; 32].as_ptr(), ignore, &mut core).is_null());
            let call = |command: &str, args: &str| {
                let reply = mimir_call(core, c(command).as_ptr(), c(args).as_ptr());
                let value: Value = serde_json::from_str(read(reply)).unwrap();
                mimir_free(reply);
                value
            };
            assert_eq!(call("me", "{}"), json!({ "ok": null }));
            assert_eq!(call("friends", "{}")["error"]["code"], "signedOut");
            assert_eq!(call("send", "bozuk")["error"]["code"], "other");
            let folder = c(std::env::temp_dir().to_str().unwrap());
            let error = mimir_open(server.as_ptr(), folder.as_ptr(), [1; 32].as_ptr(), ignore, &mut core);
            assert!(!error.is_null());
            mimir_free(error);
        }
        let _ = std::fs::remove_file(path);
    }
}
