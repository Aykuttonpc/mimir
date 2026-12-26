//! Arayüzlerin (masaüstü penceresi, iPhone) çağırdığı tek yüzey: komut adı ve JSON.

use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};

use crate::{Client, Error, Result};

pub fn dispatch(client: &Client, command: &str, args: &Value) -> Result<Value> {
    let text = |name: &str| -> Result<String> { arg(args, name) };
    match command {
        "version" => out(client.version()?),
        "me" => out(client.me().filter(|_| client.signed_in())),
        "account" => out(client.me()),
        "login" => out(client.login(&text("username")?, &text("password")?)?),
        "register" => out(client.register(&text("invite")?, &text("email")?, &text("username")?, &text("password")?)?),
        "logout" => out(client.logout()?),
        "conversations" => out(client.conversations()?),
        "refreshConversations" => {
            client.refresh_conversations()?;
            out(client.conversations()?)
        }
        "openDirect" => out(client.open_direct(&text("userId")?)?),
        "messages" => out(client.messages(&text("conversationId")?, arg(args, "before")?)?),
        "markRead" => out(client.mark_read(&text("conversationId")?)?),
        "sync" => out(client.sync()?),
        "send" => out(client.send(&text("conversationId")?, &text("text")?)?),
        "retry" => out(client.retry(&text("id")?)?),
        "edit" => out(client.edit(&text("id")?, &text("text")?)?),
        "delete" => out(client.delete(&text("id")?)?),
        "friends" => out(client.friends()?),
        "friendRequests" => out(client.friend_requests()?),
        "acceptFriend" => out(client.accept_friend(&text("id")?)?),
        "rejectFriend" => out(client.reject_friend(&text("id")?)?),
        "addFriend" => out(client.add_friend(&text("input")?)?),
        "pendingUsers" => out(client.pending_users()?),
        "decideUser" => out(client.decide_user(&text("userId")?, arg(args, "approve")?)?),
        "invitations" => out(client.invitations()?),
        "createInvitation" => out(client.create_invitation(&text("note")?, arg(args, "days")?)?),
        "revokeInvitation" => out(client.revoke_invitation(&text("id")?)?),
        "security" => out(client.security(&text("userId")?)?),
        "trustDevices" => {
            let curves: Vec<String> = arg(args, "curves")?;
            out(client.trust_devices(&text("userId")?, &curves)?)
        }
        "approveOwnDevice" => out(client.approve_own_device(&text("deviceId")?, &text("curve25519")?)?),
        "removeOwnDevice" => out(client.remove_own_device(&text("deviceId")?)?),
        "createGroup" => {
            let members: Vec<String> = arg(args, "members")?;
            out(client.create_group(&text("name")?, &members, arg(args, "pomodoro")?)?)
        }
        "groupSecurity" => out(client.group_security(&text("conversationId")?)?),
        "encryptGroup" => out(client.encrypt_group(&text("conversationId")?)?),
        "resetGroup" => out(client.reset_group(&text("conversationId")?)?),
        "addMembers" => {
            let users: Vec<String> = arg(args, "userIds")?;
            out(client.add_members(&text("conversationId")?, &users)?)
        }
        "removeMember" => out(client.remove_member(&text("conversationId")?, &text("userId")?)?),
        "leaveGroup" => out(client.leave_group(&text("conversationId")?)?),
        "room" => out(client.room(&text("conversationId")?, &text("action")?, args["value"].clone())?),
        "turnCredentials" => out(client.turn_credentials()?),
        "groupCall" => out(client.group_call(&text("conversationId")?)?),
        "joinCall" => out(client.join_call(&text("conversationId")?, &text("session")?)?),
        "beatCall" => out(client.beat_call(&text("conversationId")?, &text("session")?, arg(args, "muted")?)?),
        "leaveCall" => out(client.leave_call(&text("conversationId")?, &text("session")?)?),
        "signalCall" => out(client.signal_call(
            &text("conversationId")?,
            &text("session")?,
            &text("toUser")?,
            &text("toSession")?,
            &args["signal"],
        )?),
        other => Err(Error::BadCommand(other.to_owned())),
    }
}

/// Arayüze giden hata: `code` davranışı seçer, `message` kullanıcıya gösterilir.
pub fn error_json(error: &Error) -> Value {
    let code = match error {
        Error::Network => "network",
        Error::SignedOut => "signedOut",
        Error::UpgradeRequired => "upgradeRequired",
        Error::OtherAccount => "otherAccount",
        Error::NeedsApproval => "needsApproval",
        Error::NoDevices => "noDevices",
        Error::GroupNotReady(_) => "groupNotReady",
        Error::GroupNotJoined => "groupNotJoined",
        _ => "other",
    };
    json!({ "code": code, "message": error.to_string() })
}

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T> {
    serde_json::from_value(args[name].clone()).map_err(|_| Error::BadCommand(name.to_owned()))
}

fn out<T: Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|e| Error::Storage(e.to_string()))
}
