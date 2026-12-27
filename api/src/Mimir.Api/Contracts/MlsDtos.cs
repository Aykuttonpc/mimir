using System.ComponentModel.DataAnnotations;

namespace Mimir.Api.Contracts;

// ─────────────────────── /mls (şifreli gruplar, ADR-028) ─────────

public static class MlsLimits
{
    public const int MaxPackage = 8_000;
    public const int MaxPackagesPerDevice = 100;
    public const int MaxCommit = 1_500_000;
    public const int MaxWelcome = 1_500_000;
    /// <summary> 50 üye × 10 cihaz. </summary>
    public const int MaxDevices = 500;
    public const int MaxMembers = 50;
}

public record KeyPackageDto(
    [Required, StringLength(100, MinimumLength = 1)] string Id,
    [Required, StringLength(MlsLimits.MaxPackage, MinimumLength = 1)] string Content,
    bool LastResort = false
);

public record UploadKeyPackagesRequest(
    [Required, MinLength(1), MaxLength(MlsLimits.MaxPackagesPerDevice)] List<KeyPackageDto> Packages
);

public record KeyPackageCountResponse(int Count, bool HasLastResort);

/// <summary> Kimlikler Curve25519 anahtarıdır: istemci yalnızca kendi rehberinde olanı ister. </summary>
public record ClaimKeyPackagesRequest(
    [Required, MinLength(1), MaxLength(MlsLimits.MaxDevices)] List<string> Devices
);

public record ClaimedKeyPackageDto(Guid UserId, string Curve25519, string Content, bool LastResort);

/// <summary>
/// `Joined`: soran cihaz grubun içinde. `Stale`: ağaçta çıkarılması gereken cihaz var.
/// `Waiting`: eklenebilecek ama ağaçta olmayan bir üye cihazı var.
/// </summary>
public record MlsGroupDto(
    Guid ConversationId, int Generation, long Epoch, bool Joined, bool Stale, bool Waiting);

public record MlsDeviceDto(Guid UserId, string Curve25519);

/// <summary> Grubun şifrelenmesini bekleten kişi; `Label` boşsa hiç kayıtlı cihazı yoktur. </summary>
public record MlsBlockerDto(Guid UserId, string Username, string? Label);

/// <summary>
/// `Missing`: paketi olup ağaçta olmayan üye cihazı. `Gone`: ağaçta kalmış ama silinmiş ya da
/// kişisi ayrılmış cihaz. `FromStart`: grup baştan şifreli kuruldu; `Generation` 0 iken
/// anahtarı henüz kurulmamıştır.
/// </summary>
public record MlsStateDto(
    bool Encrypted,
    int Generation,
    long Epoch,
    bool Joined,
    bool Stale,
    List<Guid> Members,
    List<MlsDeviceDto> Rejoining,
    List<MlsDeviceDto> Missing,
    List<MlsDeviceDto> Gone,
    bool Ready,
    List<MlsBlockerDto> Blockers,
    bool CanReset,
    bool FromStart = false
);

/// <summary>
/// `Epoch` üstüne kurulduğu dönem; kuruluşta 0. `Added` ve `Removed` cihazların Curve25519
/// anahtarlarıdır. `AddedUsers` ve `RemovedUsers` sohbet üyeliğini aynı işlemde değiştirir.
/// </summary>
public record SubmitCommitRequest(
    [Required] Guid Id,
    int Generation,
    long Epoch,
    [Required, StringLength(MlsLimits.MaxCommit, MinimumLength = 1)] string Content,
    [StringLength(MlsLimits.MaxWelcome)] string? Welcome,
    [MaxLength(MlsLimits.MaxDevices)] List<string>? Added,
    [MaxLength(MlsLimits.MaxDevices)] List<string>? Removed,
    [MaxLength(MlsLimits.MaxMembers)] List<Guid>? AddedUsers,
    [MaxLength(MlsLimits.MaxMembers)] List<Guid>? RemovedUsers
);

public record CommitAcceptedDto(int Generation, long Epoch);
public record MlsCommitDto(Guid Id, int Generation, long Epoch, Guid SenderId, string Content, DateTime CreatedAt);
public record MlsAckRequest(int Generation, long Epoch);
public record MlsWelcomeDto(Guid Id, Guid ConversationId, int Generation, long Epoch, string Content, DateTime CreatedAt);

/// <summary> Grubun anahtarı ya da şifreli üyeliği değişti; istemci eşitler. </summary>
public record GroupKeysChangedEvent(Guid ConversationId);
