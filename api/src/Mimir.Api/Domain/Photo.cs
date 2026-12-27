namespace Mimir.Api.Domain;

/// <summary>
/// Teslim bekleyen bir fotoğrafın kaydı (ADR-031). Şifreli baytlar diskte, <see cref="Id"/> adlı
/// dosyadadır; sunucu anahtarı ve görüntünün türünü bilmez.
/// </summary>
public class Photo
{
    public Guid Id { get; set; }
    public Guid ConversationId { get; set; }
    public Guid UploaderId { get; set; }

    /// <summary> Fotoğrafı taşıyacak mesaj. Mesaj yüklemeden sonra gelir; o silinince dosya da silinir. </summary>
    public Guid MessageId { get; set; }
    public int Size { get; set; }
    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
}
