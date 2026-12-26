namespace Mimir.Api.Domain;

/// <summary> Küçültülmüş profil fotoğrafı. Kullanıcı satırından ayrı durur; her kullanıcı sorgusu resmi taşımasın. </summary>
public class UserAvatar
{
    public Guid UserId { get; set; }
    /// <summary> Fotoğraf her değiştiğinde yenilenir; istemci elindekinin eskidiğini buradan anlar. </summary>
    public Guid Version { get; set; } = Guid.NewGuid();
    public byte[] Jpeg { get; set; } = [];
}
