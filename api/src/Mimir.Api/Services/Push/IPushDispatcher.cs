namespace Mimir.Api.Services.Push;

// ADR-017: Signal-only push. İçerik gönderilmez — mobile uyandığında
// kendi backend'inden çeker.
public interface IPushDispatcher
{
    /// <summary>
    /// Sprint #14: Conversation-aware. recipientUserId = bildirimi alacak kişi.
    /// senderUserId = gönderen. conversationId = ChatScreen'i hangi konv için açacağımız.
    /// </summary>
    Task SendNewMessageSignalAsync(Guid recipientUserId, Guid senderUserId, Guid conversationId, CancellationToken ct = default);

    /// <summary> Gelen arama: cihaz uyanıp bekleyen teklifi sunucudan alır, arayan bile bildirilmez. </summary>
    Task SendIncomingCallSignalAsync(Guid recipientUserId, CancellationToken ct = default);

    /// <summary> Odak/mola değişti ya da plan saati geldi (planned); cihaz ayrıntıyı sunucumuzdan okur. </summary>
    Task SendPomodoroSignalAsync(Guid recipientUserId, bool planned, CancellationToken ct = default);
}
