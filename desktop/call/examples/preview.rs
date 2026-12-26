//! Arayüz önizlemesi, arama motoruyla: ses ve görüntü üretilmiştir, gerçek aygıt açılmaz.

#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../../core/examples/preview.rs"]
mod preview;

use std::sync::Arc;

use common::Synthetic;
use mimir_call::{Desk, Kind};
use mimir_client::background::Update;
use serde_json::{json, Value};

struct Calls {
    desk: Desk,
    runtime: tokio::runtime::Runtime,
}

impl preview::Extra for Calls {
    fn answer(&self, name: &str, args: &Value) -> Option<(&'static str, Vec<u8>)> {
        if name == "frame" {
            let number = |name: &str| args[name].as_u64().unwrap_or(0) as u32;
            let kind: Kind = serde_json::from_value(args["kind"].clone()).ok()?;
            let session = args["session"].as_str()?.to_owned();
            let frame = self.desk.frame(
                session,
                kind,
                number("after"),
                number("width"),
                number("height"),
            );
            return Some(("application/octet-stream", self.runtime.block_on(frame)));
        }
        let reply = match name {
            "voice" => self.desk.dispatch(args["command"].as_str()?, &args["args"]),
            _ => Ok(Value::Null),
        };
        let reply = reply.map_or_else(|error| json!({ "error": error }), |ok| json!({ "ok": ok }));
        Some(("application/json", reply.to_string().into_bytes()))
    }

    fn on_update(&self, update: &Update) {
        self.desk.on_update(update);
    }
}

fn main() {
    preview::run(|client, updates| {
        let shade = 60 + (std::process::id() % 5) as u8 * 30;
        let updates = updates.clone();
        let notify = move |state| {
            updates
                .lock()
                .unwrap()
                .push(json!({ "type": "voice", "state": state }))
        };
        let mut devices = Synthetic::new(shade);
        // Ölçüm için: MIMIR_PREVIEW_SCREEN=2560x1440
        if let Some((w, h)) = std::env::var("MIMIR_PREVIEW_SCREEN")
            .ok()
            .and_then(|s| Some((s.split_once('x')?.0.parse().ok()?, s.split_once('x')?.1.parse().ok()?)))
        {
            devices.screen = (w, h, 15);
        }
        let desk = Desk::new(client.clone(), Arc::new(devices), notify).unwrap();
        Arc::new(Calls {
            desk,
            runtime: tokio::runtime::Runtime::new().unwrap(),
        })
    });
}
