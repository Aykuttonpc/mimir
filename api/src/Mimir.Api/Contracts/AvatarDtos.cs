using System.ComponentModel.DataAnnotations;

namespace Mimir.Api.Contracts;

public record AvatarDto(Guid UserId, string Username, Guid Version);
/// <summary> Resim JSON içinde base64 olarak taşınır; istemcilerin tek bir istek yolu kalsın. </summary>
public record AvatarImageDto(Guid Version, byte[] Jpeg);
public record SetAvatarRequest([Required] byte[] Jpeg);
