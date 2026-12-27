//! Şifreli grupların masaüstü ve iPhone tarafı. Akışın kendisi bütün istemcilerde ortaktır
//! (`mimir_crypto::group_flow`); burada yalnızca ağ, saklama ve rehber ona bağlanır.

use std::collections::HashMap;
use std::sync::Mutex;

use mimir_crypto::group_flow::{FlowError, GroupFlow, GroupHost, GroupNotice, GroupSecurityView};
use mimir_crypto::{Item, OpenedItem, StatePart};

use crate::api::{now_ms, parse_ms};
use crate::client::{Pending, Session};
use crate::store::{Row, Stored};
use crate::{Client, Error, Result};

const NAMES: &str = "groupNames";

struct Host<'a> {
    client: &'a Client,
    session: &'a Session,
    /// Akışın tanımadığı hata; dönüşte olduğu gibi geri verilir.
    held: Mutex<Option<Error>>,
}

type Flow<T> = std::result::Result<T, FlowError>;

impl Host<'_> {
    fn lower<T>(&self, outcome: Result<T>) -> Flow<T> {
        outcome.map_err(|e| match e {
            Error::Refused(status, code) => FlowError::Refused { status, code },
            Error::Network => FlowError::Network,
            Error::NeedsApproval => FlowError::NeedsApproval,
            Error::NoDevices => FlowError::NoDevices,
            Error::GroupNotReady(names) => FlowError::NotReady { names },
            Error::GroupNotJoined => FlowError::NotJoined,
            Error::Group(kind) => FlowError::Group { kind },
            other => {
                let reason = other.to_string();
                *self.held.lock().unwrap() = Some(other);
                FlowError::Host { reason }
            }
        })
    }

    fn raise<T>(&self, outcome: Flow<T>) -> Result<T> {
        outcome.map_err(|e| match e {
            FlowError::Refused { status, code } => Error::Refused(status, code),
            FlowError::Network => Error::Network,
            FlowError::NeedsApproval => Error::NeedsApproval,
            FlowError::NoDevices => Error::NoDevices,
            FlowError::NotReady { names } => Error::GroupNotReady(names),
            FlowError::NotJoined => Error::GroupNotJoined,
            FlowError::Group { kind } => Error::Group(kind),
            FlowError::Host { reason } => self.held.lock().unwrap().take().unwrap_or(Error::Storage(reason)),
        })
    }
}

impl GroupHost for Host<'_> {
    fn request(&self, method: String, path: String, body: Option<String>) -> Flow<String> {
        let body = body.and_then(|b| serde_json::from_str(&b).ok());
        self.lower(self.client.api.send(&method, &path, body).map(|reply| reply.to_string()))
    }

    fn save(&self, parts: Vec<StatePart>) -> Flow<()> {
        self.lower(self.client.store.save_parts(&parts))
    }

    fn refresh_directory(&self, user_id: String, force: bool) -> Flow<()> {
        self.lower(self.client.refresh_directory(self.session, &user_id, force).map(|_| ()))
    }

    fn drain(&self) -> Flow<()> {
        self.lower(self.client.drain_pages(self.session))
    }

    fn refresh_conversations(&self) -> Flow<()> {
        self.lower(self.client.load_conversations(self.session).map(|_| ()))
    }

    fn names(&self) -> Flow<HashMap<String, String>> {
        self.lower(self.client.store.get(NAMES).map(Option::unwrap_or_default))
    }

    fn remember_names(&self, names: HashMap<String, String>) -> Flow<()> {
        self.lower(self.client.store.put(NAMES, &names))
    }

    fn note(&self, notice: GroupNotice) -> Flow<()> {
        let at = notice.created_at.as_deref().map(parse_ms).filter(|at| *at > 0).unwrap_or_else(now_ms);
        self.lower(self.client.store.save(&Row {
            id: notice.id,
            conversation: notice.conversation_id,
            created_at_ms: at,
            unread: false,
            data: Stored {
                sender: notice.by_user_id,
                body: notice.body,
                status: "notice".into(),
                edited: false,
                written_at_ms: at,
            },
        }))
    }
}

impl Client {
    fn flow<T>(&self, session: &Session, step: impl FnOnce(GroupFlow, &Host) -> Flow<T>) -> Result<T> {
        let host = Host { client: self, session, held: Mutex::default() };
        let outcome = step(session.flow.with(&host), &host);
        host.raise(outcome)
    }

    pub(crate) fn save_groups(&self, session: &Session) -> Result<()> {
        self.flow(session, |flow, _| flow.save())
    }

    pub(crate) fn publish_key_packages(&self, session: &Session) -> Result<()> {
        self.flow(session, |flow, _| flow.publish_key_packages())
    }

    /// Mesajlarla birlikte grupları da eşitler; cihazı onay bekleyenleri döndürür.
    pub(crate) fn sync_all(&self, session: &Session) -> Result<Vec<String>> {
        self.flow(session, |flow, _| flow.sync())
    }

    pub(crate) fn open_group(&self, session: &Session, row: &Pending) -> Result<OpenedItem> {
        self.flow(session, |flow, _| flow.open(&row.sender_id, &row.conversation_id, &row.id, &row.content))
    }

    pub(crate) fn post_to_group<T>(
        &self,
        session: &Session,
        item: &Item,
        post: impl Fn(&str) -> Result<T>,
    ) -> Result<T> {
        self.flow(session, |flow, host| flow.post(item, |content| host.lower(post(content))))
    }

    pub(crate) fn add_own_devices(&self, session: &Session) {
        let _ = self.flow(session, |flow, _| {
            flow.add_own_devices();
            Ok(())
        });
    }

    // ───────────── Kullanıcının kararları ─────────────

    pub fn group_security(&self, conversation: &str) -> Result<GroupSecurityView> {
        self.decide(|flow| flow.security(conversation))
    }

    /// Yeni grup baştan şifreli açılır; hazır olmayan üye sonradan katılır.
    pub fn create_group(&self, name: &str, members: &[String], pomodoro: bool) -> Result<String> {
        self.decide(|flow| flow.create(name, members, pomodoro))
    }

    /// Grubu geri dönüşsüz olarak şifreliye çevirir.
    pub fn encrypt_group(&self, conversation: &str) -> Result<()> {
        self.decide(|flow| flow.encrypt(conversation))
    }

    /// Anahtarı kimsede kalmayan ya da bozulan grubu yeni anahtarla baştan kurar.
    pub fn reset_group(&self, conversation: &str) -> Result<()> {
        self.decide(|flow| flow.reset(conversation))
    }

    pub fn add_members(&self, conversation: &str, users: &[String]) -> Result<()> {
        self.decide(|flow| flow.add_members(conversation, users))
    }

    pub fn remove_member(&self, conversation: &str, user: &str) -> Result<()> {
        self.decide(|flow| flow.remove_member(conversation, user))
    }

    pub fn leave_group(&self, conversation: &str) -> Result<()> {
        self.decide(|flow| flow.leave(conversation))
    }

    fn decide<T>(&self, step: impl FnOnce(GroupFlow) -> Flow<T>) -> Result<T> {
        let _guard = self.lock();
        let session = self.session()?;
        self.flow(&session, |flow, _| step(flow))
    }
}
