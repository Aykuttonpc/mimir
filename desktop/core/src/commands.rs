//! Arayüzlerin (masaüstü penceresi, iPhone) çağırdığı tek yüzey: komut adı ve JSON.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};

use crate::{Client, Error, Result};

pub fn dispatch(client: &Client, command: &str, args: &Value) -> Result<Value> {
    let text = |name: &str| -> Result<String> { arg(args, name) };
    match command {
        "version" => out(client.version()?),
        "me" => out(client.account().filter(|_| client.signed_in())),
        "account" => out(client.account()),
        "login" => out(client.login(&text("username")?, &text("password")?)?),
        "register" => out(client.register(&text("invite")?, &text("email")?, &text("username")?, &text("password")?)?),
        "avatars" => out(client.avatars(args["refresh"] == true)?),
        "setAvatar" => out(client.set_avatar(&text("jpeg")?)?),
        "removeAvatar" => out(client.remove_avatar()?),
        "registerPush" => out(client.register_push(&text("token")?, &text("platform")?)?),
        "unregisterPush" => out(client.unregister_push(&text("token")?)?),
        "forgotPassword" => out(client.forgot_password(&text("account")?)?),
        "resetPassword" => out(client.reset_password(&text("account")?, &text("code")?, &text("password")?)?),
        "logout" => out(client.logout()?),
        "deleteAccount" => out(client.delete_account(&text("password")?)?),
        "deviceRemoved" => out(client.device_removed()?),
        "ownDevicesWaiting" => out(client.own_devices_waiting()?),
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
        // Kimlik hemen döner; yükleme ve gönderme `retry` ile başlar.
        "addPhoto" => {
            let jpeg = STANDARD.decode(text("data")?).map_err(|_| Error::BadPhoto)?;
            out(client.add_photo(&text("conversationId")?, jpeg)?)
        }
        "photo" => out(STANDARD.encode(client.photo(&text("id")?)?)),
        "retry" => out(client.retry(&text("id")?)?),
        "edit" => out(client.edit(&text("id")?, &text("text")?)?),
        "delete" => out(client.delete(&text("id")?)?),
        "online" => out(client.online()),
        "friends" => out(client.friends()?),
        "friendRequests" => out(client.friend_requests()?),
        "acceptFriend" => out(client.accept_friend(&text("id")?)?),
        "rejectFriend" => out(client.reject_friend(&text("id")?)?),
        "addFriend" => out(client.add_friend(&text("input")?)?),
        "createFriendCode" => out(client.create_friend_code(arg(args, "faceToFace")?)?),
        "regenerateFriendKey" => out(client.regenerate_friend_key()?),
        "profile" => out(client.profile()?),
        "setPrivacy" => out(client.set_privacy(arg(args, "shareLastSeen")?, arg(args, "shareReadReceipts")?)?),
        "typing" => out(client.typing(&text("conversationId")?, arg(args, "typing")?)),
        "pendingUsers" => out(client.pending_users()?),
        "decideUser" => out(client.decide_user(&text("userId")?, arg(args, "approve")?)?),
        "invitations" => out(client.invitations()?),
        "createInvitation" => out(client.create_invitation(&text("note")?, arg(args, "days")?)?),
        "revokeInvitation" => out(client.revoke_invitation(&text("id")?)?),
        "monitorUrl" => out(client.monitor_url()?),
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
        "group" => out(client.group(&text("conversationId")?)?),
        "renameGroup" => out(client.rename_group(&text("conversationId")?, &text("name")?)?),
        "addMember" => out(client.add_members(&text("conversationId")?, &[text("userId")?])?),
        "deleteGroup" => out(client.delete_group(&text("conversationId")?)?),
        "removeFriend" => out(client.remove_friend(&text("userId")?)?),
        "changePassword" => out(client.change_password(&text("current")?, &text("new")?)?),
        "room" => out(client.room(&text("conversationId")?, &text("action")?, args["value"].clone())?),
        "turnCredentials" => out(client.turn_credentials()?),
        "groupCall" => out(client.group_call(&text("conversationId")?)?),
        "joinCall" => out(client.join_call(&text("conversationId")?, &text("session")?)?),
        "ringingCalls" => out(client.ringing_calls()?),
        "declineCall" => out(client.decline_call(&text("conversationId")?)?),
        "beatCall" => out(client.beat_call(
            &text("conversationId")?,
            &text("session")?,
            arg(args, "muted")?,
            args["camera"] == true,
            args["screen"] == true,
        )?),
        "leaveCall" => out(client.leave_call(&text("conversationId")?, &text("session")?)?),
        "signalCall" => out(client.signal_call(
            &text("conversationId")?,
            &text("session")?,
            &text("toUser")?,
            &text("toSession")?,
            &args["signal"],
        )?),
        "callStart" => out(client.call_start(&text("session")?, arg(args, "muted")?)),
        "callEvent" => out(client.call_event(arg(args, "event")?)?),
        other => Err(Error::BadCommand(other.to_owned())),
    }
}

/// Arayüze giden hata: `code` davranışı seçer, `message` kullanıcıya gösterilir.
pub fn error_json(error: &Error) -> Value {
    let code = match error {
        Error::Network => "network",
        Error::SignedOut => "signedOut",
        Error::DeviceRemoved => "deviceRemoved",
        Error::UpgradeRequired => "upgradeRequired",
        Error::OtherAccount => "otherAccount",
        Error::NeedsApproval => "needsApproval",
        Error::PhotoGone => "gone",
        Error::NoDevices => "noDevices",
        Error::GroupNotReady(_) => "groupNotReady",
        Error::GroupNotJoined => "groupNotJoined",
        // Arama, yer dolu ile oturum düştü ayrımını koddan yapar.
        Error::Refused(_, code) if matches!(code.as_str(), "camera_full" | "screen_busy") => code,
        Error::Refused(404, code) if matches!(code.as_str(), "replaced" | "ended") => code,
        Error::Refused(404, _) => "gone",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yeri_alinan_oturum_dusenden_ayrilir() {
        let code = |status, code: &str| error_json(&Error::Refused(status, code.into()))["code"].clone();
        assert_eq!(code(404, "replaced"), "replaced");
        assert_eq!(code(404, "ended"), "ended");
        assert_eq!(code(404, ""), "gone");
        assert_eq!(code(409, "camera_full"), "camera_full");
        assert_eq!(code(409, "replaced"), "other");
    }
}
