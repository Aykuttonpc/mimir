import Foundation

struct RegisterRequest: Encodable {
    let invitationToken: String
    let email: String
    let username: String
    let password: String
}

struct RegisterResponse: Decodable {
    let userId: String
    let status: String
    let message: String
}

struct ApiErrorBody: Decodable {
    let error: String
}

struct Me: Decodable {
    let id: String
    let username: String
    let friendKey: String?
    let isAdmin: Bool
}

struct PendingUser: Decodable, Identifiable {
    let id: String
    let username: String
    let email: String
}

struct Invitation: Decodable, Identifiable {
    let id: String
    let note: String?
    let expiresAtMs: Int64
    let redeemedBy: String?
    /// Active, Used, Expired
    let status: String
}

struct NewInvitation: Decodable {
    let token: String
    let expiresAtMs: Int64
}

struct Conversation: Decodable, Identifiable, Hashable {
    let id: String
    let title: String
    let direct: Bool
    let pomodoro: Bool
    let peer: String?
    /// Birebir her zaman şifreli; grup, şifrelemesi açıldıysa.
    let encrypted: Bool
    let lastText: String?
    let lastAtMs: Int64?
    let unread: Int
}

struct GroupMember: Decodable, Identifiable {
    let userId: String
    let username: String
    /// Owner, Admin, Member
    let role: String
    var id: String { userId }
}

struct GroupBlocker: Decodable {
    let username: String
    /// Boşsa kişinin hiç cihazı yok.
    let label: String?
}

struct SecuredMember: Decodable, Identifiable {
    let userId: String
    let username: String
    /// Grubun mesajlarını okuyabilen cihaz sayısı
    let devices: Int
    let needsApproval: Bool
    let left: Bool
    /// Uygulamasını güncelleyince kendiliğinden katılacak
    let waiting: Bool
    var id: String { userId }
}

struct GroupSecurity: Decodable {
    let encrypted: Bool
    /// Bu cihaz grubun anahtarına sahip
    let joined: Bool
    let canEncrypt: Bool
    let canReset: Bool
    let blockers: [GroupBlocker]
    let members: [SecuredMember]
    let text: String
}

struct GroupDetail: Decodable {
    let name: String?
    let members: [GroupMember]
}

struct MessagePhoto: Decodable, Equatable {
    let width: Int
    let height: Int
}

struct Message: Decodable, Identifiable, Equatable {
    let id: String
    let sender: String
    let mine: Bool
    let body: String
    /// sending, sent, failed, received, unreadable, notice (üyelik bildirimi)
    let status: String
    let edited: Bool
    let createdAtMs: Int64
    let photo: MessagePhoto?
}

struct Friend: Decodable, Identifiable {
    let userId: String
    let username: String
    let isOnline: Bool
    let lastSeenAtMs: Int64?
    var id: String { userId }
}

struct FriendRequest: Decodable, Identifiable {
    let id: String
    let otherUsername: String
    let direction: String

    var isIncoming: Bool { direction.caseInsensitiveCompare("Incoming") == .orderedSame }
}

struct Device: Decodable, Identifiable {
    let deviceId: String
    let curve25519: String
    let label: String
    let trusted: Bool
    let thisDevice: Bool
    /// Kendi öbür cihazımla ortak kod; iki ekranda aynıysa araya giren yoktur.
    let code: String?
    var id: String { deviceId }
}

struct Security: Decodable {
    /// none, trusted, newDevice, changed
    let trust: String
    let safetyNumber: String?
    let devices: [Device]
}

struct Profile: Decodable {
    let friendKey: String?
    var shareLastSeen: Bool
    var shareReadReceipts: Bool
}

struct FriendCode: Decodable {
    let url: String
    /// QR'ın satırları, "1" koyu; bağlantıda boş.
    let qr: [String]
}

struct AppVersion: Decodable {
    let required: Bool
}
