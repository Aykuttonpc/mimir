//! Arama durum makinesi: ağ ve medya olmadan, saati elle ilerleterek.

use mimir_crypto::{
    CallAction, CallCore, CallEvent, LinkState, Participant, PeerStatus, SendOutcome, Showing, SignalKind, Source,
};
use serde_json::{json, Value};

const A: &str = "aaaaaaaa-0000-0000-0000-000000000001";
const B: &str = "bbbbbbbb-0000-0000-0000-000000000002";
const C: &str = "cccccccc-0000-0000-0000-000000000003";

fn sdp() -> String {
    sdp_with(&["audio", "video", "video", "audio"])
}

fn sdp_with(kinds: &[&str]) -> String {
    let print = vec!["AB"; 32].join(":");
    let mut out = String::from("v=0\r\ns=-\r\n");
    for kind in kinds {
        out += &format!("m={kind} 9 UDP/TLS/RTP/SAVPF 96\r\na=fingerprint:sha-256 {print}\r\na=sendrecv\r\n");
    }
    out
}

fn person(session: &str) -> Participant {
    Participant {
        user_id: format!("user-{}", &session[..1]),
        username: session[..1].to_owned(),
        session_id: session.to_owned(),
        muted: false,
        camera: false,
        screen: false,
    }
}

fn people(sessions: &[&str]) -> Vec<Participant> {
    sessions.iter().map(|s| person(s)).collect()
}

fn joined(me: &str, all: &[&str]) -> (CallCore, Vec<CallAction>) {
    let core = CallCore::new(me.to_owned(), true, false);
    let out = core.handle(CallEvent::Joined { participants: people(all) }, 0);
    (core, out)
}

fn signal(from: &str, body: Value) -> CallEvent {
    CallEvent::Signal { from_user: person(from).user_id, from_session: from.to_owned(), body: body.to_string() }
}

fn offer_from(from: &str, n: &str) -> CallEvent {
    signal(from, json!({ "type": "offer", "v": 3, "sdp": sdp(), "n": n, "state": state(1, false, false) }))
}

fn state(seq: u64, camera: bool, screen: bool) -> Value {
    json!({ "type": "state", "v": 3, "seq": seq, "muted": false, "camera": camera, "screen": screen,
            "want": { "camera": "small", "screen": true } })
}

fn offered(out: &[CallAction]) -> Vec<i64> {
    out.iter().filter_map(|a| if let CallAction::CreateOffer { link, .. } = a { Some(*link) } else { None }).collect()
}

fn answered(out: &[CallAction]) -> Option<i64> {
    out.iter().find_map(|a| if let CallAction::CreateAnswer { link, .. } = a { Some(*link) } else { None })
}

fn sent(out: &[CallAction]) -> Vec<(i64, SignalKind, Value)> {
    out.iter()
        .filter_map(|a| match a {
            CallAction::Send { ticket, kind, body, .. } => Some((*ticket, *kind, serde_json::from_str(body).unwrap())),
            _ => None,
        })
        .collect()
}

fn beat(out: &[CallAction]) -> Option<(i64, bool, bool)> {
    out.iter().find_map(|a| match a {
        CallAction::Beat { ticket, camera, screen, .. } => Some((*ticket, *camera, *screen)),
        _ => None,
    })
}

/// A teklif eder, B yanıtlar; A'nın makinesi ve bağlantısı döner.
fn connected() -> (CallCore, i64) {
    let (core, out) = joined(A, &[A, B]);
    let link = offered(&out)[0];
    let (ticket, _, body) = sent(&core.handle(CallEvent::LocalSdp { link, sdp: sdp() }, 100)).remove(0);
    core.handle(CallEvent::SendDone { ticket, outcome: SendOutcome::Sent }, 110);
    let answer = json!({ "type": "answer", "v": 3, "sdp": sdp(), "n": body["n"], "state": state(1, false, false) });
    let out = core.handle(signal(B, answer), 200);
    assert!(out.iter().any(|a| matches!(a, CallAction::ApplyAnswer { .. })));
    core.handle(CallEvent::Link { link, state: LinkState::Connected }, 300);
    assert_eq!(core.view().peers[0].status, PeerStatus::Connected);
    (core, link)
}

#[test]
fn joiner_offers_and_others_wait() {
    let (_, out) = joined(A, &[A, B, C]);
    assert_eq!(offered(&out).len(), 2);

    let (core, out) = joined(A, &[A]);
    assert!(offered(&out).is_empty());
    assert!(offered(&core.handle(CallEvent::Roster { participants: people(&[A, B]) }, 1_000)).is_empty());
    assert!(offered(&core.handle(CallEvent::Tick, 10_900)).is_empty());
    assert_eq!(offered(&core.handle(CallEvent::Tick, 11_000)).len(), 1, "teklif gelmezse biz göndeririz");
}

#[test]
fn two_cores_connect_to_each_other() {
    let (a, out) = joined(A, &[A, B]);
    let (b, _) = joined(B, &[B]);
    let link = offered(&out)[0];
    let (_, kind, offer) = sent(&a.handle(CallEvent::LocalSdp { link, sdp: sdp() }, 1)).remove(0);
    assert_eq!(kind, SignalKind::Offer);
    // Teklif, B'nin listesi güncellenmeden varıyor.
    let theirs = answered(&b.handle(signal(A, offer), 2)).unwrap();
    let (_, kind, answer) = sent(&b.handle(CallEvent::LocalSdp { link: theirs, sdp: sdp() }, 3)).remove(0);
    assert_eq!(kind, SignalKind::Answer);
    let out = a.handle(signal(B, answer), 4);
    assert!(out.contains(&CallAction::ApplyAnswer { link, sdp: sdp() }));
    b.handle(CallEvent::Roster { participants: people(&[A, B]) }, 5);
    assert_eq!(b.view().peers.len(), 1);
}

#[test]
fn unsound_sdp_is_refused() {
    let good = sdp();
    let bad = [
        good.replace("a=fingerprint:sha-256", "a=x:sha-256"),
        good.replacen("a=fingerprint:sha-256", "a=x:sha-256", 1),
        good.replace("sha-256", "sha-1"),
        good.replacen("AB:", "ZZ:", 1),
        good.replacen("AB:", "", 1),
        good.replace("UDP/TLS/RTP/SAVPF", "RTP/SAVPF"),
        format!("{good}a=crypto:1 AES_CM_128_HMAC_SHA1_80 inline:x\r\n"),
        sdp_with(&["audio", "video", "video"]),
        sdp_with(&["audio", "video", "video", "video"]),
        sdp_with(&["video", "audio", "video", "audio"]),
        sdp_with(&["audio", "video", "video", "audio", "audio"]),
        sdp_with(&["audio", "video", "application"]),
        format!("{good}{}", "a=x\r\n".repeat(20_000)),
        String::new(),
    ];
    for sdp in bad {
        let (core, _) = joined(A, &[A]);
        let body = json!({ "type": "offer", "v": 3, "sdp": sdp, "n": "1", "state": state(1, false, false) });
        assert!(core.handle(signal(B, body), 1).is_empty(), "kabul edildi: {}", &sdp[..sdp.len().min(200)]);

        // Kendi motorumuzun ürettiği de aynı denetimden geçer.
        let (core, out) = joined(A, &[A, B]);
        assert!(sent(&core.handle(CallEvent::LocalSdp { link: offered(&out)[0], sdp }, 1)).is_empty());
    }
}

#[test]
fn answer_must_match_the_offer() {
    let (core, out) = joined(A, &[A, B]);
    let link = offered(&out)[0];
    let (_, _, body) = sent(&core.handle(CallEvent::LocalSdp { link, sdp: sdp() }, 1)).remove(0);
    let answer = |n: &Value| signal(B, json!({ "type": "answer", "v": 3, "sdp": sdp(), "n": n, "state": state(1, false, false) }));
    assert!(core.handle(answer(&json!("eski")), 2).is_empty());
    assert!(!core.handle(answer(&body["n"]), 3).is_empty());
    assert!(core.handle(answer(&body["n"]), 4).is_empty(), "ikinci kez uygulanmaz");
}

#[test]
fn glare_keeps_the_smaller_sessions_offer() {
    // A küçük: kendi teklifi geçerli kalır.
    let (core, out) = joined(A, &[A, B]);
    core.handle(CallEvent::LocalSdp { link: offered(&out)[0], sdp: sdp() }, 1);
    assert_eq!(answered(&core.handle(offer_from(B, "b1"), 2)), None);

    // B büyük: kendi teklifini bırakıp yanıtlar; aynı teklif ikinci kez gelirse yok sayılır.
    let (core, out) = joined(B, &[A, B]);
    let mine = offered(&out)[0];
    core.handle(CallEvent::LocalSdp { link: mine, sdp: sdp() }, 1);
    let out = core.handle(offer_from(A, "a1"), 2);
    assert!(out.contains(&CallAction::CloseLink { link: mine }));
    assert!(answered(&out).is_some());
    assert_eq!(answered(&core.handle(offer_from(A, "a1"), 3)), None);
}

#[test]
fn signals_from_the_wrong_place_are_dropped() {
    let (core, _) = connected();
    let before = core.view();
    // Listede olmayan oturumdan durum.
    assert!(core.handle(signal(C, state(9, true, true)), 400).is_empty());
    // Oturum doğru, kişi yanlış.
    let body = state(9, true, true).to_string();
    let forged = CallEvent::Signal { from_user: "user-c".into(), from_session: B.into(), body };
    assert!(core.handle(forged, 400).is_empty());
    // Bozuk gövde.
    let junk = CallEvent::Signal { from_user: "user-b".into(), from_session: B.into(), body: "{".into() };
    assert!(core.handle(junk, 400).is_empty());
    assert_eq!(core.view(), before);
}

#[test]
fn old_clients_are_marked_not_answered() {
    for version in [Value::Null, json!(2)] {
        let (core, _) = joined(A, &[A, B]);
        let out = core.handle(signal(B, json!({ "type": "offer", "v": version, "sdp": sdp(), "n": "1" })), 1);
        assert_eq!(answered(&out), None);
        assert_eq!(core.view().peers[0].status, PeerStatus::Outdated);
    }
}

#[test]
fn video_needs_both_the_peer_and_the_server() {
    let (core, _) = connected();
    core.handle(signal(B, state(2, true, false)), 400);
    assert!(!core.view().peers[0].camera, "sunucu henüz söylemedi");
    let mut list = people(&[A, B]);
    list[1].camera = true;
    list[1].screen = true;
    core.handle(CallEvent::Roster { participants: list }, 500);
    let peer = core.view().peers.remove(0);
    assert!(peer.camera);
    assert!(!peer.screen, "yalnızca sunucunun sözüyle görüntü açılmaz");

    // Eski sıra numarası yok sayılır.
    core.handle(signal(B, state(2, false, true)), 600);
    core.handle(signal(B, state(1, false, true)), 600);
    assert!(core.view().peers[0].camera);
    core.handle(signal(B, state(3, false, true)), 700);
    assert_eq!(core.view().stage.unwrap().source, Source::Screen);
}

#[test]
fn camera_starts_only_after_the_server_agrees() {
    let (core, _) = connected();
    let out = core.handle(CallEvent::SetCamera { on: true }, 1_000);
    let (ticket, camera, _) = beat(&out).unwrap();
    assert!(camera);
    assert!(!out.iter().any(|a| matches!(a, CallAction::Start { .. })));
    assert!(core.view().camera_pending && !core.view().camera);

    let out = core.handle(CallEvent::BeatOk { ticket, participants: people(&[A, B]) }, 1_100);
    assert!(out.contains(&CallAction::Start { source: Source::Camera }));
    let (_, kind, body) = sent(&out).remove(0);
    assert_eq!((kind, &body["camera"]), (SignalKind::State, &json!(true)));
    assert_eq!(core.plan()[0].camera.as_ref().unwrap().max_kbps, 150);
}

#[test]
fn refused_claim_never_captures() {
    let (core, _) = connected();
    let (ticket, ..) = beat(&core.handle(CallEvent::SetScreen { on: true }, 1_000)).unwrap();
    let out = core.handle(CallEvent::BeatRefused { ticket, code: "screen_busy".into() }, 1_100);
    assert!(out.contains(&CallAction::Refused { source: Source::Screen, code: "screen_busy".into() }));
    let (_, _, screen) = beat(&out).unwrap();
    assert!(!screen);
    assert!(!core.view().screen && !core.view().screen_pending);
}

#[test]
fn turning_off_during_the_claim_wins() {
    let (core, _) = connected();
    let (ticket, ..) = beat(&core.handle(CallEvent::SetCamera { on: true }, 1_000)).unwrap();
    let out = core.handle(CallEvent::SetCamera { on: false }, 1_050);
    assert_eq!(beat(&out), None, "ilk istek bitmeden ikincisi çıkmaz");
    let out = core.handle(CallEvent::BeatOk { ticket, participants: people(&[A, B]) }, 1_100);
    assert!(!out.iter().any(|a| matches!(a, CallAction::Start { .. })));
    let (_, camera, _) = beat(&out).unwrap();
    assert!(!camera, "ayrılan yer geri verilir");
}

#[test]
fn turning_off_does_not_wait_for_the_network() {
    let (core, _) = connected();
    let (ticket, ..) = beat(&core.handle(CallEvent::SetCamera { on: true }, 1_000)).unwrap();
    core.handle(CallEvent::BeatOk { ticket, participants: people(&[A, B]) }, 1_100);
    let out = core.handle(CallEvent::SetCamera { on: false }, 1_200);
    assert_eq!(out[0], CallAction::Stop { source: Source::Camera });
    assert_eq!(core.plan()[0].camera, None);
}

#[test]
fn failed_state_is_retried_with_the_latest() {
    let (core, _) = connected();
    let (ticket, _, first) = sent(&core.handle(CallEvent::SetMuted { muted: true }, 1_000)).remove(0);
    assert!(sent(&core.handle(CallEvent::SetMuted { muted: false }, 1_010)).is_empty(), "kişi başına tek gönderim");
    core.handle(CallEvent::SetMuted { muted: true }, 1_020);
    assert!(sent(&core.handle(CallEvent::SendDone { ticket, outcome: SendOutcome::Failed }, 1_100)).is_empty());
    let (_, _, again) = sent(&core.handle(CallEvent::Tick, 3_100)).remove(0);
    assert_eq!(again["muted"], true);
    assert!(again["seq"].as_u64() > first["seq"].as_u64());
}

#[test]
fn hidden_screen_asks_for_no_video() {
    let (core, _) = connected();
    assert!(sent(&core.handle(CallEvent::SetShowing { showing: Showing::Hidden, pinned: None }, 1_000)).is_empty());
    let (_, _, body) = sent(&core.handle(CallEvent::Tick, 1_300)).remove(0);
    assert_eq!(body["want"], json!({ "camera": "none", "screen": false }));
}

#[test]
fn unwanted_video_is_not_encoded() {
    let (core, _) = connected();
    let (ticket, ..) = beat(&core.handle(CallEvent::SetScreen { on: true }, 1_000)).unwrap();
    core.handle(CallEvent::BeatOk { ticket, participants: people(&[A, B]) }, 1_100);
    assert!(core.plan()[0].screen.is_some());
    let mut body = state(2, false, false);
    body["want"] = json!({ "camera": "none", "screen": false });
    core.handle(signal(B, body), 1_200);
    assert_eq!(core.plan()[0].screen, None);
}

#[test]
fn needs_approval_is_shown_and_retried() {
    let (core, out) = joined(A, &[A, B]);
    let (ticket, ..) = sent(&core.handle(CallEvent::LocalSdp { link: offered(&out)[0], sdp: sdp() }, 1)).remove(0);
    core.handle(CallEvent::SendDone { ticket, outcome: SendOutcome::NeedsApproval }, 10);
    assert_eq!(core.view().peers[0].status, PeerStatus::NeedsApproval);
    assert_eq!(offered(&core.handle(CallEvent::Tick, 8_010)).len(), 1);
}

#[test]
fn broken_links_and_network_changes_reconnect() {
    let (core, link) = connected();
    core.handle(CallEvent::Link { link, state: LinkState::Disconnected }, 1_000);
    assert_eq!(core.view().peers[0].status, PeerStatus::Reconnecting);
    core.handle(CallEvent::Link { link, state: LinkState::Connected }, 2_000);
    assert!(offered(&core.handle(CallEvent::Tick, 9_000)).is_empty(), "kendiliğinden düzeldi");

    core.handle(CallEvent::Link { link, state: LinkState::Failed }, 10_000);
    let out = core.handle(CallEvent::Tick, 10_500);
    let next = offered(&out)[0];
    assert!(out.contains(&CallAction::CloseLink { link }));
    assert!(core.handle(CallEvent::Link { link, state: LinkState::Connected }, 10_600).is_empty(), "eski bağlantı");

    core.handle(CallEvent::NetworkChanged, 11_000);
    assert_ne!(offered(&core.handle(CallEvent::Tick, 11_200)), vec![next]);
}

#[test]
fn leaving_and_stale_rosters() {
    let (core, link) = connected();
    assert!(core.handle(CallEvent::Roster { participants: people(&[B]) }, 1_000).is_empty(), "bizi bilmeyen liste eskidir");
    let out = core.handle(CallEvent::Roster { participants: people(&[A]) }, 1_100);
    assert!(out.contains(&CallAction::CloseLink { link }));
    assert!(core.view().peers.is_empty());
}

#[test]
fn a_crowd_cannot_pile_up() {
    let (core, _) = joined(A, &[A]);
    for i in 0..20 {
        core.handle(offer_from(&format!("{i:08}-0000-0000-0000-000000000000"), "1"), 1);
    }
    assert_eq!(core.view().peers.len(), 7);
}

#[test]
fn gone_session_rejoins_with_camera_off() {
    let (core, link) = connected();
    let list = || people(&[A, B]);
    let (ticket, ..) = beat(&core.handle(CallEvent::SetMuted { muted: true }, 1_000)).unwrap();
    assert_eq!(beat(&core.handle(CallEvent::BeatGone { ticket: 9_999 }, 1_010)), None, "bilinmeyen istek");
    core.handle(CallEvent::BeatOk { ticket, participants: list() }, 1_100);
    let (ticket, ..) = beat(&core.handle(CallEvent::SetCamera { on: true }, 1_200)).unwrap();
    core.handle(CallEvent::BeatOk { ticket, participants: list() }, 1_300);

    let (ticket, ..) = beat(&core.handle(CallEvent::Tick, 17_000)).unwrap();
    let out = core.handle(CallEvent::BeatGone { ticket }, 17_100);
    assert!(out.contains(&CallAction::Stop { source: Source::Camera }));
    assert!(out.contains(&CallAction::CloseLink { link }));
    assert_eq!(out.last(), Some(&CallAction::Rejoin { muted: true }));
    assert!(core.handle(CallEvent::Tick, 40_000).is_empty(), "biten arama iş üretmez");
}

#[test]
fn another_device_of_ours_takes_over_for_good() {
    let elsewhere = || {
        let mut list = people(&[B, C]);
        list[1].user_id = person(A).user_id;
        CallEvent::Roster { participants: list }
    };
    let (core, link) = connected();
    let (ticket, ..) = beat(&core.handle(elsewhere(), 1_000)).expect("hemen sorulur");
    let out = core.handle(CallEvent::BeatGone { ticket }, 1_100);
    assert!(out.contains(&CallAction::CloseLink { link }));
    assert_eq!(out.last(), Some(&CallAction::Replaced));

    // Geç gelen eski liste aramayı bitirmez.
    let (core, _) = connected();
    let (ticket, ..) = beat(&core.handle(elsewhere(), 1_000)).unwrap();
    core.handle(CallEvent::BeatOk { ticket, participants: people(&[A, B]) }, 1_100);
    let (ticket, ..) = beat(&core.handle(CallEvent::Tick, 17_000)).unwrap();
    let out = core.handle(CallEvent::BeatGone { ticket }, 17_100);
    assert_eq!(out.last(), Some(&CallAction::Rejoin { muted: false }));

    // Çevrimdışıyken yeri alınan cihaz listeyi görmeden sorar.
    let (core, link) = connected();
    let (ticket, ..) = beat(&core.handle(CallEvent::Tick, 17_000)).unwrap();
    let out = core.handle(CallEvent::BeatRefused { ticket, code: "replaced".into() }, 17_100);
    assert!(out.contains(&CallAction::CloseLink { link }));
    assert_eq!(out.last(), Some(&CallAction::Replaced));
}

#[test]
fn a_hung_up_direct_call_is_not_rejoined() {
    let (core, link) = connected();
    let (ticket, ..) = beat(&core.handle(CallEvent::Settled, 1_000)).expect("hemen sorulur");
    let out = core.handle(CallEvent::BeatRefused { ticket, code: "ended".into() }, 1_100);
    assert!(out.contains(&CallAction::CloseLink { link }));
    assert_eq!(out.last(), Some(&CallAction::HungUp));

    // Önceki aramanın geç gelen haberi yenisini kapatmaz.
    let (core, _) = connected();
    let (ticket, ..) = beat(&core.handle(CallEvent::Settled, 1_000)).unwrap();
    let out = core.handle(CallEvent::BeatOk { ticket, participants: people(&[A, B]) }, 1_100);
    assert!(!out.contains(&CallAction::HungUp));
}

#[test]
fn unreachable_server_ends_only_a_lonely_call() {
    let run = |core: CallCore| {
        let mut now = 1_000;
        while now < 300_000 {
            now += 1_000;
            if let Some((ticket, ..)) = beat(&core.handle(CallEvent::Tick, now)) {
                if core.handle(CallEvent::BeatFailed { ticket }, now).contains(&CallAction::End) {
                    return Some(now);
                }
            }
        }
        None
    };
    assert!(run(joined(A, &[A]).0).is_some_and(|at| at > 120_000));
    assert_eq!(run(connected().0), None, "konuşma sürüyorsa sunucu kesintisi aramayı bitirmez");
}

#[test]
fn events_and_actions_travel_as_json() {
    let event: CallEvent = serde_json::from_value(json!({ "type": "signal", "fromUser": "u", "fromSession": "s", "body": "{}" })).unwrap();
    assert!(matches!(event, CallEvent::Signal { .. }));
    let action = serde_json::to_value(CallAction::Refused { source: Source::Camera, code: "camera_full".into() }).unwrap();
    assert_eq!(action, json!({ "type": "refused", "source": "camera", "code": "camera_full" }));
}
