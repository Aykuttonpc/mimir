namespace Mimir.Api.Domain;

public class User
{
    public Guid Id { get; set; } = Guid.NewGuid();
    public string Username { get; set; } = null!;
    public string Email { get; set; } = null!;
    public string PasswordHash { get; set; } = null!;
    public UserStatus Status { get; set; } = UserStatus.PendingEmail;
    public bool IsAdmin { get; set; }
    /// <summary> ADR-016: 12 char URL-safe paylaşılan key. Karşı taraf bu key ile arkadaşlık isteği gönderir. </summary>
    public string? FriendKey { get; set; }
    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
    public DateTime? UpdatedAt { get; set; }

    /// <summary> Son görülme — SignalR disconnect'te update edilir. PresenceTracker
    /// online users'ı in-memory tutar; LastSeenAt DB persist (offline kullanıcılar için). </summary>
    public DateTime? LastSeenAt { get; set; }

    /// <summary> Kapalıyken çevrimiçi durumu ve son görülme ne saklanır ne paylaşılır. </summary>
    public bool ShareLastSeen { get; set; } = true;
    /// <summary> Kapalıyken okundu bilgisi diğer üyelere gönderilmez. </summary>
    public bool ShareReadReceipts { get; set; } = true;
}
