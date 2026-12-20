using System.ComponentModel.DataAnnotations;

namespace Mimir.Api.Contracts;

// ─────────────────────── /me ─────────────────────

public record MeDto(
    Guid Id,
    string Username,
    string Email,
    string Status,
    bool IsAdmin,
    string? FriendKey,
    DateTime CreatedAt,
    bool ShareLastSeen,
    bool ShareReadReceipts
);

public record UpdatePrivacyRequest(bool? ShareLastSeen, bool? ShareReadReceipts);

public record FriendKeyDto(string FriendKey);

// ─────────────────────── friend requests ─────────

public record SendFriendRequestRequest(
    [Required, StringLength(20, MinimumLength = 6)] string FriendKey
);

public record FriendRequestDto(
    Guid Id,
    Guid OtherUserId,
    string OtherUsername,
    string Direction,        // "Incoming" | "Outgoing"
    string Status,
    DateTime CreatedAt,
    DateTime? RespondedAt
);

public record FriendDto(
    Guid UserId,
    string Username,
    DateTime FriendsSince,
    bool IsOnline,
    DateTime? LastSeenAt
);

// ─────────────────────── friend codes (QR / bağlantı) ─────────

public record CreateFriendCodeRequest(
    [Required, StringLength(10, MinimumLength = 2)] string Kind   // "Qr" | "Link"
);

public record FriendCodeDto(string Code, string Url, string Kind, DateTime ExpiresAt);

public record RedeemFriendCodeRequest(
    [Required, StringLength(64, MinimumLength = 20)] string Code
);

public record RedeemFriendCodeResponse(
    string Status,           // "Friends" | "Pending"
    Guid UserId,
    string Username,
    Guid FriendshipId
);

public record FriendCodeRedeemedEvent(
    Guid FriendshipId,
    Guid UserId,
    string Username,
    string Kind,
    string Status
);

// ─────────────────────── /me/devices (push, ADR-017) ─────────

public record RegisterDeviceRequest(
    [Required, StringLength(512, MinimumLength = 1)] string FcmToken,
    [Required, StringLength(20, MinimumLength = 3)] string Platform   // "Android" | "Ios"
);
