using System.ComponentModel.DataAnnotations;

namespace Mimir.Api.Contracts;

// ─────────────────────── /keys (uçtan uca şifreleme, ADR-024) ─────────

public record RegisterCryptoDeviceRequest(
    [Required, StringLength(44, MinimumLength = 43)] string Curve25519,
    [Required, StringLength(44, MinimumLength = 43)] string Ed25519,
    [StringLength(60)] string? Label,
    // "mimir-device:{userId}:{curve25519}" metninin Ed25519 imzası
    [Required, StringLength(88, MinimumLength = 86)] string Signature
);

public record OneTimeKeyDto(
    [Required, StringLength(32, MinimumLength = 1)] string KeyId,
    [Required, StringLength(44, MinimumLength = 43)] string Key,
    [Required, StringLength(88, MinimumLength = 86)] string Signature
);

public record UploadOneTimeKeysRequest(
    [Required, MinLength(1), MaxLength(100)] List<OneTimeKeyDto> Keys
);

public record CryptoDeviceDto(
    Guid DeviceId,
    Guid UserId,
    string Curve25519,
    string Ed25519,
    string Label,
    DateTime CreatedAt
);

public record OwnCryptoDeviceDto(
    Guid DeviceId,
    string Curve25519,
    string Ed25519,
    string Label,
    DateTime CreatedAt,
    int OneTimeKeyCount,
    bool HasFallbackKey
);

public record OneTimeKeyCountResponse(int Count);

public record ClaimedDeviceKeyDto(
    Guid DeviceId,
    string Curve25519,
    string Ed25519,
    OneTimeKeyDto? OneTimeKey,  // null: cihazın hiç anahtarı yok, oturum şimdilik kurulamaz
    bool IsFallback             // true: tek kullanımlık anahtar tükenmiş, yedek anahtar verildi
);
