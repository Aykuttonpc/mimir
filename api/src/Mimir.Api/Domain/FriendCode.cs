namespace Mimir.Api.Domain;

/// <summary>
/// Tek kullanımlık arkadaş ekleme kodu. QR ya da paylaşılan bağlantı içinde taşınır;
/// ham kod yalnızca üretildiği anda döner, DB hash saklar.
/// </summary>
public class FriendCode
{
    public Guid Id { get; set; } = Guid.NewGuid();

    /// <summary> SHA-256 hex. </summary>
    public string CodeHash { get; set; } = null!;

    public Guid IssuerId { get; set; }
    public FriendCodeKind Kind { get; set; }

    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
    public DateTime ExpiresAt { get; set; }

    public Guid? RedeemedByUserId { get; set; }
    public DateTime? RedeemedAt { get; set; }
}

public enum FriendCodeKind
{
    /// <summary> Yüz yüze okutulur: kısa ömürlü, kullanılınca arkadaşlık doğrudan kurulur. </summary>
    Qr,

    /// <summary> Uzaktan paylaşılır: uzun ömürlü, kullanılınca üretenin onayına düşer. </summary>
    Link,
}
