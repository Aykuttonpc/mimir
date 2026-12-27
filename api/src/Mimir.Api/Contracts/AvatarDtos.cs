using System.ComponentModel.DataAnnotations;

namespace Mimir.Api.Contracts;

/// <summary> `Key` isteği yapan cihaza mühürlü anahtardır; sahibi henüz göndermediyse boştur. </summary>
public record AvatarDto(Guid UserId, string Username, Guid Version, string? Key);
/// <summary> Şifreli bayt JSON içinde base64 olarak taşınır; istemcilerin tek bir istek yolu kalsın. </summary>
public record AvatarDataDto(Guid Version, byte[] Data);
public record SetAvatarRequest(Guid Version, [Required] byte[] Data);

public record AvatarMissingDto(Guid? Version, List<AvatarDeviceDto> Devices);
public record AvatarDeviceDto(Guid UserId, Guid DeviceId, string Curve25519);
public record ShareAvatarRequest(Guid Version, [Required, MaxLength(500)] List<AvatarKeyDto> Keys);
public record AvatarKeyDto(Guid DeviceId, [Required, MaxLength(AvatarLimits.MaxKey)] string Content);

public static class AvatarLimits
{
    /// <summary> 96 KB fotoğraf, tek kullanımlık sayı ve doğrulama etiketi. </summary>
    public const int MaxData = 96 * 1024 + 40;
    public const int MaxKey = 4_000;
}
