//! Pencerenin çağırdığı arama komutları. Tauri'den bağımsızdır; önizleme sunucusu da bunu kullanır.

use std::sync::Arc;
use std::time::Duration;

use mimir_client::background::Update;
use mimir_client::{commands, Client};
use mimir_crypto::call::Showing;
use serde_json::{json, Value};

use crate::engine::Engine;
use crate::hub::Kind;
use crate::media::{Choice, Devices};
use crate::server::Group;

/// Yeni kare gelmezse istek boş döner; kapanan bir kutunun isteği asılı kalmasın.
const FRAME_WAIT: Duration = Duration::from_secs(1);
const MAX_SIDE: u32 = 4096;

pub struct Desk {
    client: Arc<Client>,
    engine: Engine,
    devices: Arc<dyn Devices>,
}

impl Desk {
    /// `notify` aramanın her değişen durumunu alır; arama bitince null.
    pub fn new(
        client: Arc<Client>,
        devices: Arc<dyn Devices>,
        notify: impl Fn(Value) + Send + Sync + 'static,
    ) -> std::io::Result<Self> {
        Ok(Self {
            client,
            engine: Engine::new(devices.clone(), notify)?,
            devices,
        })
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Bekletebilir; arayüz iş parçacığında çağrılmaz.
    pub fn dispatch(&self, command: &str, args: &Value) -> Result<Value, Value> {
        let text = |name: &str| {
            args[name]
                .as_str()
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        let on = |name: &str| args[name].as_bool().unwrap_or(false);
        match command {
            "state" => return Ok(self.engine.state()),
            "join" => {
                let conversation = text("conversationId").ok_or_else(|| bad("conversationId"))?;
                for (choice, name) in [
                    (Choice::Microphone, "microphone"),
                    (Choice::Speaker, "speaker"),
                ] {
                    self.devices.choose(choice, text(name));
                }
                let server = Group {
                    client: self.client.clone(),
                    conversation: conversation.clone(),
                };
                return self
                    .engine
                    .join(Arc::new(server), &conversation, on("muted"))
                    .map_err(|e| commands::error_json(&e));
            }
            "leave" => self.engine.leave(),
            "mute" => self.engine.set_muted(on("muted")),
            "camera" => self.engine.set_camera(on("on"), text("device")),
            "share" => self.engine.share_screen(text("source"), on("sound")),
            "stopShare" => self.engine.stop_screen(),
            "show" => {
                let showing = serde_json::from_value::<Showing>(args["showing"].clone())
                    .map_err(|_| bad("showing"))?;
                self.engine.set_showing(showing, text("pinned"));
            }
            "devices" => return Ok(json!(self.devices.list())),
            "sources" => return Ok(json!(self.devices.sources())),
            "microphone" => return Ok(json!(self.devices.choose(Choice::Microphone, text("id")))),
            "speaker" => return Ok(json!(self.devices.choose(Choice::Speaker, text("id")))),
            _ => return Err(bad(command)),
        }
        Ok(Value::Null)
    }

    /// `after`tan sonraki kare, gösterileceği boya küçültülmüş hâlde. Kare yoksa boş döner.
    pub async fn frame(
        &self,
        session: String,
        kind: Kind,
        after: u32,
        width: u32,
        height: u32,
    ) -> Vec<u8> {
        let Some((seq, frame)) = self
            .engine
            .hub()
            .next(&(session, kind), after, FRAME_WAIT)
            .await
        else {
            return Vec::new();
        };
        let (width, height) = (width.clamp(2, MAX_SIDE), height.clamp(2, MAX_SIDE));
        tokio::task::spawn_blocking(move || frame.fit(width, height).pack(seq))
            .await
            .unwrap_or_default()
    }

    /// Uygulama kapanırken: aygıtlar bırakılır, ötekiler bizi kira dolana kadar aramada görmesin diye beklenir.
    pub fn close(&self) {
        let state = self.engine.state();
        self.engine.leave();
        let (Some(conversation), Some(session)) =
            (state["conversationId"].as_str(), state["session"].as_str())
        else {
            return;
        };
        let (client, conversation, session) = (
            self.client.clone(),
            conversation.to_owned(),
            session.to_owned(),
        );
        let (told, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = client.leave_call(&conversation, &session);
            let _ = told.send(());
        });
        let _ = wait.recv_timeout(Duration::from_secs(2));
    }

    pub fn on_update(&self, update: &Update) {
        if matches!(update, Update::SignedOut | Update::UpgradeRequired) {
            self.engine.leave();
        }
        self.engine.on_update(update);
    }
}

fn bad(what: &str) -> Value {
    json!({ "code": "other", "message": format!("geçersiz istek: {what}") })
}
