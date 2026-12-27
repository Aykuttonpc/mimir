using System.ComponentModel.DataAnnotations;

namespace Mimir.Api.Contracts;

// ──────────────────── Messages ────────────────────

/// <summary>
/// Şifreli içerik her alıcı cihaz için ayrı zarf taşır; sınır buna göre geniştir. `Id` istemcinin
/// zarfa bağladığı mesaj kimliğidir: sunucu bir mesajı başka kimlikle yeniden gösteremez.
/// </summary>
public record SendMessageRequest(
    [Required, StringLength(MessageLimits.MaxContentLength, MinimumLength = 1)] string Content,
    Guid? Id = null
);

public static class MessageLimits
{
    public const int MaxContentLength = 64_000;
    public const string SealedPrefix = "mimir-e2ee:";
    public static bool IsSealed(string? content) =>
        content is not null && content.StartsWith(SealedPrefix, StringComparison.Ordinal);
    public static bool IsDirectEnvelope(string content) => content.StartsWith("mimir-e2ee:2:", StringComparison.Ordinal);
}

/// <summary>
/// Sprint #14: Message taşıyıcısı artık ConversationId. SenderId her zaman gönderen.
/// Read receipts ConversationMember.LastReadAt üzerinden gider (ConversationReadEvent).
/// </summary>
public record MessageDto(
    Guid Id,
    Guid ConversationId,
    Guid SenderId,
    string Content,
    DateTime CreatedAt,
    DateTime? EditedAt,
    DateTime? DeletedAt
);

/// <summary>
/// Teslim bekleyen mesaj. `Seq` alındı bildiriminde geri gönderilir. `DeletedAt` doluysa
/// mesaj silinmiştir; `EditedAt` doluysa içerik güncel hâlidir.
/// </summary>
public record PendingMessageDto(
    long Seq,
    Guid Id,
    Guid ConversationId,
    Guid SenderId,
    string Content,
    DateTime CreatedAt,
    DateTime? EditedAt,
    DateTime? DeletedAt,
    bool Unread
);

public record AckMessagesRequest([Required, MaxLength(1000)] List<long> Seqs);

/// <summary> Mesaj sunucudan silinmişse hangi sohbete ait olduğu `ConversationId` ile bildirilir. </summary>
public record EditMessageRequest(
    [Required, StringLength(MessageLimits.MaxContentLength, MinimumLength = 1)] string Content,
    Guid? ConversationId = null
);
// SenderId: sunucu teslim ettiği mesajı saklamadığı için sahipliği alıcı kendi kaydıyla doğrular.
public record MessageEditedEvent(Guid MessageId, Guid ConversationId, string Content, DateTime EditedAt, Guid SenderId);
public record MessageDeletedEvent(Guid MessageId, Guid ConversationId, DateTime DeletedAt, Guid SenderId);

// ──────────────────── Conversations (Sprint #14) ────────────────────

/// <summary>
/// ChatList satırı. DM: name=null, OtherUserId/OtherUsername doldurulur.
/// Group: name dolu, OtherUser* null, MemberCount geçerli.
/// </summary>
public record ConversationDto(
    Guid Id,
    string Type,                    // "Dm" | "Group"
    string? Name,                   // group adı (DM'de null)
    Guid? OtherUserId,              // DM için "diğer üye"
    string? OtherUsername,
    int MemberCount,
    string? LastMessageContent,
    DateTime? LastMessageAt,
    bool LastMessageFromMe,
    int UnreadCount,
    bool Pomodoro = false
);

public record ConversationMemberDto(
    Guid UserId,
    string Username,
    string Role,                    // "Owner" | "Admin" | "Member"
    DateTime JoinedAt,
    DateTime? LastReadAt
);

public record ConversationDetailDto(
    Guid Id,
    string Type,
    string? Name,
    Guid CreatedById,
    DateTime CreatedAt,
    DateTime? LastActivityAt,
    List<ConversationMemberDto> Members,
    bool Pomodoro = false
);

public record CreateConversationRequest(
    [Required] string Type,                         // "Dm" | "Group"
    [StringLength(100, MinimumLength = 1)] string? Name,
    [Required, MinLength(1), MaxLength(50)] List<Guid> MemberIds,  // self hariç
    bool Pomodoro = false
);

/// <summary> Baştan şifreli grup; kimliği istemci üretir. </summary>
public record CreateEncryptedGroupRequest(
    Guid Id,
    [Required, StringLength(100, MinimumLength = 1)] string Name,
    [Required, MinLength(1), MaxLength(50)] List<Guid> MemberIds,
    bool Pomodoro = false
);

public record RenameConversationRequest(
    [Required, StringLength(100, MinimumLength = 1)] string Name
);

public record AddMemberRequest([Required] Guid UserId);

// Realtime events
public record ConversationReadEvent(Guid ConversationId, Guid UserId, DateTime LastReadAt);
public record ConversationMemberAddedEvent(Guid ConversationId, ConversationMemberDto Member);
public record ConversationMemberRemovedEvent(Guid ConversationId, Guid UserId);
public record ConversationRenamedEvent(Guid ConversationId, string Name);

// Legacy compat (varsa eski client'ta okuma kaldı)
public record ActiveUserDto(Guid Id, string Username);

// ──────────────────── Typing / Presence ────────────────────

public record TypingEvent(Guid ConversationId, Guid FromUserId, bool IsTyping);
public record PresenceChangedEvent(Guid UserId, bool Online, DateTime? LastSeenAt);

// ──────────────────── WebRTC voice call signaling (Sprint #12 — DM only) ─────────

public record IncomingCallEvent(Guid CallerId, string CallerUsername, string SdpOffer);
public record CallAnsweredEvent(Guid AnswererId, string SdpAnswer);
public record IceCandidateEvent(Guid FromUserId, string Candidate);
public record CallSimpleEvent(Guid FromUserId);

/// <summary> Arama, aynı hesabın başka bir cihazında cevaplandı ya da reddedildi. </summary>
public record CallHandledEvent(Guid PeerUserId);

public record TurnCredentialsDto(
    List<string> Urls,
    string Username,
    string Credential,
    long ExpiresAt
);
