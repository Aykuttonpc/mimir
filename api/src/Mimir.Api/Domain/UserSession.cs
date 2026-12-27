namespace Mimir.Api.Domain;

/// <summary>
/// Bir girişten çıkışa kadar süren oturum. Erişim belirteci ve bütün yenileme belirteçleri
/// ona bağlıdır; kapanınca hepsi birden geçersiz olur.
/// </summary>
public class UserSession
{
    public const string DeviceRemoved = "device_removed";
    public const string SignedOut = "signed_out";

    public Guid Id { get; set; } = Guid.NewGuid();
    public Guid UserId { get; set; }

    /// <summary> Oturumun imzasıyla kaydettiği cihaz anahtarı; cihaz kaydına kadar boştur. </summary>
    public string? DeviceKey { get; set; }
    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
    public DateTime? ClosedAt { get; set; }
    public string? CloseReason { get; set; }
}

/// <summary> Hesaptan kaldırılmış cihazın kimliği; aynı anahtarla bir daha kaydolunamaz. </summary>
public class RemovedDevice
{
    public Guid UserId { get; set; }
    public string Curve25519Key { get; set; } = null!;
    public string Ed25519Key { get; set; } = null!;
    public DateTime RemovedAt { get; set; } = DateTime.UtcNow;
}
