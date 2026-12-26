namespace Mimir.Api.Domain;

/// <summary>
/// Uçtan uca şifreleme cihazı (ADR-024). Sunucu yalnızca açık anahtarları tutar;
/// özel anahtarlar cihazdan çıkmaz.
/// </summary>
public class CryptoDevice
{
    public Guid Id { get; set; } = Guid.NewGuid();
    public Guid UserId { get; set; }

    /// <summary> Kimlik (Curve25519) açık anahtarı, dolgusuz base64. </summary>
    public string Curve25519Key { get; set; } = null!;

    /// <summary> İmza (Ed25519) açık anahtarı, dolgusuz base64. </summary>
    public string Ed25519Key { get; set; } = null!;

    public string Label { get; set; } = "";

    /// <summary>
    /// Cihazın kimlik anahtarı üzerindeki kendi imzası. Karşı taraf bunu kendisi doğrular;
    /// imzası saklanmamış eski kayıtlar dizinde gösterilmez.
    /// </summary>
    public string? Signature { get; set; }

    /// <summary> Bu cihazı onaylayan, aynı kullanıcıya ait eski cihaz ve onay imzası. </summary>
    public string? ApprovedByEd25519 { get; set; }
    public string? ApprovalSignature { get; set; }

    /// <summary>
    /// Tek kullanımlık anahtarlar tükenince verilen imzalı yedek anahtar; verilince silinmez.
    /// </summary>
    public string? FallbackKeyId { get; set; }
    public string? FallbackKey { get; set; }
    public string? FallbackKeySignature { get; set; }

    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
    public DateTime LastSeenAt { get; set; } = DateTime.UtcNow;
}

/// <summary>
/// Cihazın imzalı tek kullanımlık anahtarı. Bir oturum kurulurken verilir ve silinir.
/// </summary>
public class OneTimeKey
{
    public Guid Id { get; set; } = Guid.NewGuid();
    public Guid DeviceId { get; set; }

    public string KeyId { get; set; } = null!;
    public string Key { get; set; } = null!;
    public string Signature { get; set; } = null!;

    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
}
