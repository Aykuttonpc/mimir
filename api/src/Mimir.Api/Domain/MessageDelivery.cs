namespace Mimir.Api.Domain;

/// <summary>
/// Bir mesajın bir üyeye teslim edilmeyi beklediğini gösterir. Üyenin cihazı mesajı
/// aldığını bildirince satır silinir; bekleyen kimse kalmayınca mesajın kendisi de silinir.
/// </summary>
public class MessageDelivery
{
    /// <summary> Kuyruk sırası. İstemci aldığı sırayı bildirir; sonradan yeniden kuyruğa girenler silinmez. </summary>
    public long Seq { get; set; }
    public Guid MessageId { get; set; }
    public Guid UserId { get; set; }

    /// <summary> Teslim edilecek cihaz. Üyenin kayıtlı cihazı yoksa boştur; ilk bağlanan cihaz alır. </summary>
    public Guid? DeviceId { get; set; }
    public DateTime QueuedAt { get; set; } = DateTime.UtcNow;
}
