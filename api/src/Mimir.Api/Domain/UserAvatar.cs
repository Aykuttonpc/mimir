namespace Mimir.Api.Domain;

/// <summary> Cihazda şifrelenmiş profil fotoğrafı (ADR-032). Sunucu içini açamaz. </summary>
public class UserAvatar
{
    public Guid UserId { get; set; }
    /// <summary> İstemci üretir ve anahtarla birlikte mühürler; sunucu eski fotoğrafı yenisi diye sunamaz. </summary>
    public Guid Version { get; set; }
    public byte[] Data { get; set; } = [];
}

/// <summary> Fotoğraf anahtarının tek bir cihaz için mühürlenmiş hâli. </summary>
public class AvatarKey
{
    public Guid OwnerId { get; set; }
    public Guid DeviceId { get; set; }
    public string Content { get; set; } = null!;
}
