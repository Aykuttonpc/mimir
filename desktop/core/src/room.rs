//! Grup kurma, pomodoro odası ve grup araması.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use mimir_crypto::{CallCore, CallEvent, Item, ItemKind, PeerTrust};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::api::now_ms;
use crate::client::Client;
use crate::{Error, Result};

/// Odaktayken susturulan sohbetler ve o sırada gelen mesaj sayısı.
#[derive(Default)]
pub(crate) struct Quiet(HashMap<String, (Instant, u32)>);

impl Quiet {
    /// Mesaj susturulduysa sayar ve true döner.
    pub(crate) fn hold(&mut self, conversation: &str) -> bool {
        match self.0.get_mut(conversation) {
            Some((until, held)) if *until > Instant::now() => {
                *held += 1;
                true
            }
            _ => false,
        }
    }

    fn follow(&mut self, conversation: &str, state: &Value) {
        let focusing = state["seated"] == true && state["phase"] == "Focus" && state["paused"] == false;
        let until = Instant::now() + Duration::from_secs(state["secondsLeft"].as_u64().unwrap_or(0));
        match self.0.get_mut(conversation) {
            Some(entry) if focusing => entry.0 = until,
            Some(entry) => entry.0 = Instant::now(),
            None if focusing => {
                self.0.insert(conversation.to_owned(), (until, 0));
            }
            None => {}
        }
    }

    fn take(&mut self, conversation: &str) -> u32 {
        self.0.remove(conversation).map_or(0, |(_, held)| held)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SignalRow {
    conversation_id: String,
    from_user_id: String,
    from_session_id: String,
    to_session_id: String,
    payload: String,
}

impl Client {
    /// Üyeleri ve rolleriyle grubun ayrıntısı.
    pub fn group(&self, conversation: &str) -> Result<Value> {
        self.api.call("GET", &format!("api/conversations/{conversation}"), None)
    }

    pub fn rename_group(&self, conversation: &str, name: &str) -> Result<()> {
        self.api.send("PATCH", &format!("api/conversations/{conversation}"), Some(json!({ "name": name })))?;
        self.refresh_conversations()
    }

    pub fn add_member(&self, conversation: &str, user: &str) -> Result<()> {
        self.add_members(conversation, &[user.to_owned()])
    }

    pub fn delete_group(&self, conversation: &str) -> Result<()> {
        self.api.send("DELETE", &format!("api/conversations/{conversation}"), None)?;
        self.refresh_conversations()
    }

    /// Odadaki her düğme bir eylemdir; yanıt odanın güncel durumudur.
    pub fn room(&self, conversation: &str, action: &str, value: Value) -> Result<Value> {
        let (method, path) = match action {
            "state" => ("GET", ""),
            "seen" => ("POST", "/seen"),
            "join" => ("POST", "/seat"),
            "leave" => ("DELETE", "/seat"),
            "goal" => ("PUT", "/goal"),
            "goalResult" => ("PUT", "/goal/result"),
            "pickLesson" => ("PUT", "/lesson"),
            "addLesson" => ("POST", "/lessons"),
            "renameLesson" => ("PUT", "/lessons/"),
            "deleteLesson" => ("DELETE", "/lessons/"),
            "addTask" => ("POST", "/tasks"),
            "tickTask" => ("PUT", "/tasks/"),
            "deleteTask" => ("DELETE", "/tasks/"),
            "clearTasks" => ("POST", "/tasks/clear"),
            "dailyGoal" => ("PUT", "/daily-goal"),
            "start" => ("POST", "/start"),
            "pause" => ("POST", "/pause"),
            "skip" => ("POST", "/skip"),
            "stop" => ("POST", "/stop"),
            "settings" => ("PUT", "/settings"),
            "music" => ("PUT", "/music"),
            "calendar" => ("GET", "/calendar"),
            "addSession" => ("POST", "/calendar"),
            "deleteSession" => ("DELETE", "/calendar/"),
            "voteSession" => ("PUT", "/calendar/"),
            "startSession" => ("POST", "/calendar/"),
            "manager" => ("PUT", "/managers/"),
            "cheer" => ("POST", "/cheer"),
            "board" => ("GET", "/board"),
            "logbook" => ("GET", "/logbook"),
            "addCard" => ("POST", "/cards"),
            "editCard" => ("PUT", "/cards/"),
            "moveCard" => ("PUT", "/cards/"),
            "deleteCard" => ("DELETE", "/cards/"),
            other => return Err(Error::BadCommand(other.to_owned())),
        };
        let mut path = format!("api/pomodoro/{conversation}{path}");
        let target = match action {
            "manager" => Some("userId"),
            "renameLesson" | "deleteLesson" => Some("lessonId"),
            "tickTask" | "deleteTask" => Some("taskId"),
            "editCard" | "moveCard" | "deleteCard" => Some("cardId"),
            "deleteSession" | "voteSession" | "startSession" => Some("sessionId"),
            _ => None,
        };
        if let Some(target) = target {
            path += value[target].as_str().ok_or_else(|| Error::BadCommand(target.into()))?;
        }
        match (action, value["month"].as_str()) {
            ("moveCard", _) => path += "/state",
            ("voteSession", _) => path += "/vote",
            ("startSession", _) => path += "/start",
            ("logbook", Some(month)) if month.bytes().all(|b| b.is_ascii_digit() || b == b'-') => path += &format!("?month={month}"),
            _ => {}
        }
        let body = matches!(method, "POST" | "PUT") && !value.is_null();
        let state = self.api.send(method, &path, body.then_some(value))?;
        // Pano ve defter yanıtı oda durumu değildir; sessizlik ona bakıp bozulmasın.
        if state["phase"].is_string() {
            self.quiet.lock().unwrap().follow(conversation, &state);
        }
        Ok(state)
    }

    /// Odak bitince: bu sürede susturulan mesaj sayısı.
    pub(crate) fn take_held(&self, conversation: &str) -> u32 {
        self.quiet.lock().unwrap().take(conversation)
    }

    /// Kendi arama makinesini bağlayamayan arayüz (iPhone) için; Kotlin ve PC `CallCore`u doğrudan kullanır.
    pub fn call_start(&self, session: &str, muted: bool) {
        *self.call.lock().unwrap() = Some((CallCore::new(session.to_owned(), true, muted), Instant::now()));
    }

    pub fn call_event(&self, event: CallEvent) -> Result<Value> {
        let call = self.call.lock().unwrap();
        let (core, since) = call.as_ref().ok_or(Error::NotFound)?;
        let actions = core.handle(event, since.elapsed().as_millis() as i64);
        Ok(json!({ "actions": actions, "view": core.view(), "plan": core.plan() }))
    }

    pub fn turn_credentials(&self) -> Result<Value> {
        self.api.call("GET", "api/call/turn-credentials", None)
    }

    pub fn group_call(&self, conversation: &str) -> Result<Value> {
        self.api.call("GET", &format!("api/groups/{conversation}/call"), None)
    }

    pub fn join_call(&self, conversation: &str, session: &str) -> Result<Value> {
        *self.call_session.lock().unwrap() = Some(session.to_lowercase());
        self.api.call("POST", &format!("api/groups/{conversation}/call/{session}"), None)
    }

    /// Bu hesabı şu anda çaldıran birebir aramalar.
    pub fn ringing_calls(&self) -> Result<Vec<Value>> {
        let list = self.api.call("GET", "api/call/ringing", None)?;
        Ok(serde_json::from_value(list).unwrap_or_default())
    }

    pub fn decline_call(&self, conversation: &str) -> Result<()> {
        self.api.send("POST", &format!("api/groups/{conversation}/call/decline"), None).map(|_| ())
    }

    pub fn beat_call(&self, conversation: &str, session: &str, muted: bool, camera: bool, screen: bool) -> Result<Value> {
        let body = json!({ "muted": muted, "camera": camera, "screen": screen });
        self.api.call("PUT", &format!("api/groups/{conversation}/call/{session}"), Some(body))
    }

    pub fn leave_call(&self, conversation: &str, session: &str) -> Result<()> {
        {
            // Başka aramaya geçilmişse geç gelen ayrılış yeni oturumu silmesin.
            let mut current = self.call_session.lock().unwrap();
            if current.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(session)) {
                *current = None;
            }
        }
        self.api.send("DELETE", &format!("api/groups/{conversation}/call/{session}"), None).map(|_| ())
    }

    /// Bağlantı bilgisini karşı tarafın cihazlarına şifreler; sunucu yalnızca taşır.
    pub fn signal_call(&self, conversation: &str, session: &str, to_user: &str, to_session: &str, body: &Value) -> Result<()> {
        let kind = match body["type"].as_str() {
            Some("offer") => ItemKind::CallOffer,
            Some("answer") => ItemKind::CallAnswer,
            Some("state") => ItemKind::CallIce,
            _ => return Err(Error::BadCommand("signal".into())),
        };
        let sealed = {
            let _guard = self.lock();
            let me = self.session()?;
            if !me.groups.may_call(conversation.to_owned(), to_user.to_owned()) {
                return Err(Error::GroupNotJoined);
            }
            match self.refresh_directory(&me, to_user, false)? {
                PeerTrust::NoDevices => return Err(Error::NoDevices),
                PeerTrust::IdentityChanged => return Err(Error::NeedsApproval),
                PeerTrust::Trusted | PeerTrust::NewDevice => {}
            }
            self.open_missing(&me, to_user)?;
            let inner = json!({ "from": session, "to": to_session, "signal": body });
            let item = Item {
                kind,
                conversation_id: conversation.to_owned(),
                id: session.to_owned(),
                body: inner.to_string(),
                sent_at_ms: now_ms(),
            };
            let sealed = me.machine.seal(to_user.to_owned(), item, None)?;
            self.persist(&me.machine)?;
            sealed
        };
        let path = format!("api/groups/{conversation}/call/{session}/signal");
        self.api.send("POST", &path, Some(json!({ "toSessionId": to_session, "payload": sealed }))).map(|_| ())
    }

    /// Bu cihazın aramasına ait değilse None. Oturumlar zarfın içindekiyle karşılaştırılır:
    /// sunucu eski bir teklifi yeni aramaya yapıştıramasın.
    pub(crate) fn open_signal(&self, event: Value) -> Result<Option<Value>> {
        let Ok(row) = serde_json::from_value::<SignalRow>(event) else { return Ok(None) };
        if self.call_session.lock().unwrap().as_deref() != Some(row.to_session_id.as_str()) {
            return Ok(None);
        }
        let _guard = self.lock();
        let session = self.session()?;
        if !session.groups.may_call(row.conversation_id.clone(), row.from_user_id.clone()) {
            return Ok(None);
        }
        let item = self.open_item(&session, &row.from_user_id, &row.conversation_id, None, &row.payload)?;
        self.persist(&session.machine)?;
        let inner: Value = serde_json::from_str(&item.body).unwrap_or_default();
        let same = |field: &str, id: &str| inner[field].as_str().is_some_and(|v| v.eq_ignore_ascii_case(id));
        let expected = match item.kind {
            ItemKind::CallOffer => "offer",
            ItemKind::CallAnswer => "answer",
            ItemKind::CallIce => "state",
            _ => return Ok(None),
        };
        if item.conversation_id != row.conversation_id
            || !same("from", &row.from_session_id)
            || !same("to", &row.to_session_id)
            || inner["signal"]["type"] != expected
        {
            return Ok(None);
        }
        Ok(Some(json!({
            "conversationId": row.conversation_id,
            "fromUserId": row.from_user_id,
            "fromSession": row.from_session_id,
            "signal": inner["signal"],
        })))
    }
}
