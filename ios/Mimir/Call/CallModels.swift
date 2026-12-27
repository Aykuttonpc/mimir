import Foundation

/// Aramanın kuralları ortak çekirdektedir (crypto/src/call.rs); buradakiler onun olay ve eylemlerinin karşılığı.
struct Participant: Decodable, Equatable {
    let userId: String
    let username: String
    let sessionId: String
    let muted: Bool
    let camera: Bool
    let screen: Bool

    init(userId: String, username: String, sessionId: String, muted: Bool = false, camera: Bool = false, screen: Bool = false) {
        self.userId = userId
        self.username = username
        self.sessionId = sessionId
        self.muted = muted
        self.camera = camera
        self.screen = screen
    }

    private enum Keys: String, CodingKey { case userId, username, sessionId, muted, camera, screen }

    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: Keys.self)
        func flag(_ key: Keys) throws -> Bool { try values.decodeIfPresent(Bool.self, forKey: key) ?? false }
        self.init(userId: try values.decode(String.self, forKey: .userId),
                  username: try values.decodeIfPresent(String.self, forKey: .username) ?? "",
                  sessionId: try values.decode(String.self, forKey: .sessionId),
                  muted: try flag(.muted), camera: try flag(.camera), screen: try flag(.screen))
    }

    var json: [String: Any] {
        ["userId": userId, "username": username, "sessionId": sessionId, "muted": muted, "camera": camera, "screen": screen]
    }
}

enum CallSource: String, Decodable { case camera, screen }
enum LinkState: String { case connected, disconnected, failed }
enum SendOutcome: String { case sent, needsApproval, failed }
enum Showing: String { case hidden, stageOnly, full }

enum CallEvent: Equatable {
    case joined([Participant])
    case roster([Participant])
    case signal(fromUser: String, fromSession: String, body: String)
    case localSdp(link: Int64, sdp: String)
    case localSdpFailed(link: Int64)
    case link(Int64, LinkState)
    case sendDone(ticket: Int64, SendOutcome)
    case beatOk(ticket: Int64, [Participant])
    case beatRefused(ticket: Int64, code: String)
    case beatFailed(ticket: Int64)
    case beatGone(ticket: Int64)
    case setMuted(Bool)
    case setCamera(Bool)
    case setScreen(Bool)
    case setShowing(Showing, pinned: String?)
    /// Sunucu birebir aramanın bittiğini bildirdi.
    case settled
    case networkChanged
    case tick

    var json: [String: Any] {
        switch self {
        case .joined(let people): ["type": "joined", "participants": people.map(\.json)]
        case .roster(let people): ["type": "roster", "participants": people.map(\.json)]
        case .signal(let user, let session, let body):
            ["type": "signal", "fromUser": user, "fromSession": session, "body": body]
        case .localSdp(let link, let sdp): ["type": "localSdp", "link": link, "sdp": sdp]
        case .localSdpFailed(let link): ["type": "localSdpFailed", "link": link]
        case .link(let link, let state): ["type": "link", "link": link, "state": state.rawValue]
        case .sendDone(let ticket, let outcome): ["type": "sendDone", "ticket": ticket, "outcome": outcome.rawValue]
        case .beatOk(let ticket, let people): ["type": "beatOk", "ticket": ticket, "participants": people.map(\.json)]
        case .beatRefused(let ticket, let code): ["type": "beatRefused", "ticket": ticket, "code": code]
        case .beatFailed(let ticket): ["type": "beatFailed", "ticket": ticket]
        case .beatGone(let ticket): ["type": "beatGone", "ticket": ticket]
        case .setMuted(let muted): ["type": "setMuted", "muted": muted]
        case .setCamera(let on): ["type": "setCamera", "on": on]
        case .setScreen(let on): ["type": "setScreen", "on": on]
        case .setShowing(let showing, let pinned):
            ["type": "setShowing", "showing": showing.rawValue, "pinned": (pinned as Any?) ?? NSNull()]
        case .settled: ["type": "settled"]
        case .networkChanged: ["type": "networkChanged"]
        case .tick: ["type": "tick"]
        }
    }
}

enum CallAction: Decodable, Equatable {
    case createOffer(link: Int64)
    case createAnswer(link: Int64, sdp: String)
    case applyAnswer(link: Int64, sdp: String)
    case closeLink(Int64)
    case send(ticket: Int64, toUser: String, toSession: String, body: String)
    case beat(ticket: Int64, muted: Bool, camera: Bool, screen: Bool)
    case start(CallSource)
    case stop(CallSource)
    case refused(CallSource, code: String)
    case rejoin
    case replaced
    case end
    /// Birebir arama kapandı; yeniden katılmak karşıdakini baştan çaldırır.
    case hungUp
    case changed

    private enum Keys: String, CodingKey {
        case type, link, sdp, ticket, toUser, toSession, body, muted, camera, screen, source, code
    }

    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: Keys.self)
        func text(_ key: Keys) throws -> String { try values.decode(String.self, forKey: key) }
        func number(_ key: Keys) throws -> Int64 { try values.decode(Int64.self, forKey: key) }
        func flag(_ key: Keys) throws -> Bool { try values.decode(Bool.self, forKey: key) }
        func source() throws -> CallSource { try values.decode(CallSource.self, forKey: .source) }

        let type = try text(.type)
        switch type {
        case "createOffer": self = .createOffer(link: try number(.link))
        case "createAnswer": self = .createAnswer(link: try number(.link), sdp: try text(.sdp))
        case "applyAnswer": self = .applyAnswer(link: try number(.link), sdp: try text(.sdp))
        case "closeLink": self = .closeLink(try number(.link))
        case "send":
            self = .send(ticket: try number(.ticket), toUser: try text(.toUser), toSession: try text(.toSession), body: try text(.body))
        case "beat":
            self = .beat(ticket: try number(.ticket), muted: try flag(.muted), camera: try flag(.camera), screen: try flag(.screen))
        case "start": self = .start(try source())
        case "stop": self = .stop(try source())
        case "refused": self = .refused(try source(), code: try text(.code))
        case "rejoin": self = .rejoin
        case "replaced": self = .replaced
        case "end": self = .end
        case "hungUp": self = .hungUp
        case "changed": self = .changed
        default:
            throw DecodingError.dataCorruptedError(forKey: .type, in: values, debugDescription: "Bilinmeyen eylem: \(type)")
        }
    }
}

enum PeerStatus: String, Decodable { case connecting, connected, reconnecting, needsApproval, outdated }

struct CallPeer: Decodable, Equatable {
    var userId: String
    var username: String
    var session: String
    var link: Int64?
    var status: PeerStatus
    var muted: Bool
    var camera: Bool
    var screen: Bool
}

struct CallStage: Decodable, Equatable {
    let session: String
    let source: CallSource
}

struct CallView: Decodable, Equatable {
    var muted = false
    var camera = false
    var screen = false
    /// Sunucudan yer bekleniyor.
    var cameraPending = false
    var screenPending = false
    var peers: [CallPeer] = []
    /// Büyük gösterilecek görüntü; yoksa eşit kutular çizilir.
    var stage: CallStage?
}

struct VideoEncoding: Decodable, Equatable {
    let scaleDown: Double
    let fps: Int
    let minKbps: Int
    let maxKbps: Int
}

/// Bir bağlantıya şu an ne gönderileceği. Boşsa kodlayıcı durur.
struct SendPlan: Decodable, Equatable {
    let link: Int64
    let camera: VideoEncoding?
    let screen: VideoEncoding?
}

struct CallStep: Decodable {
    var actions: [CallAction] = []
    var view = CallView()
    var plan: [SendPlan] = []
}
