import Foundation

struct LoginRequest: Encodable {
    let usernameOrEmail: String
    let password: String
}

struct AuthResponse: Codable {
    let accessToken: String
    let accessExpiresAt: String
    let refreshToken: String
    let refreshExpiresAt: String
    let username: String
    let isAdmin: Bool
}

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

struct RefreshRequest: Encodable {
    let refreshToken: String
}

struct MeDto: Decodable {
    let id: String
    let username: String
    let email: String
    let isAdmin: Bool
    let friendKey: String?
}

struct ConversationDto: Decodable, Identifiable, Hashable {
    let id: String
    let type: String
    let name: String?
    let otherUserId: String?
    let otherUsername: String?
    let lastMessageContent: String?
    let lastMessageAt: String?
    let lastMessageFromMe: Bool
    let unreadCount: Int

    var isGroup: Bool { type.caseInsensitiveCompare("Group") == .orderedSame }
    var displayName: String { name ?? otherUsername ?? "(silinmiş)" }
}

struct MessageDto: Decodable, Identifiable, Equatable {
    let id: String
    let conversationId: String
    let senderId: String
    let content: String
    let createdAt: String
    let editedAt: String?
    let deletedAt: String?
}

struct SendMessageRequest: Encodable {
    let content: String
}

struct CreateConversationRequest: Encodable {
    let type: String
    let name: String?
    let memberIds: [String]
}

struct CreateConversationResponse: Decodable {
    let id: String
    let type: String
}

struct FriendDto: Decodable, Identifiable {
    let userId: String
    let username: String
    let isOnline: Bool?
    var id: String { userId }
}

struct FriendRequestDto: Decodable, Identifiable {
    let id: String
    let otherUserId: String
    let otherUsername: String
    let direction: String
    let status: String

    var isIncoming: Bool { direction.caseInsensitiveCompare("Incoming") == .orderedSame }
}

struct SendFriendRequestRequest: Encodable {
    let friendKey: String
}

struct ApiErrorBody: Decodable {
    let error: String
}
