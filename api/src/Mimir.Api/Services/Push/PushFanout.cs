namespace Mimir.Api.Services.Push;

/// <summary> Android ile iPhone'un uyandırma yolu ayrıdır; biri kapalıyken öteki çalışır. </summary>
public class PushFanout(FcmDispatcher android, ApnsDispatcher iphone) : IPushDispatcher
{
    public Task SendNewMessageSignalAsync(Guid recipientUserId, Guid senderUserId, Guid conversationId, CancellationToken ct = default) =>
        Task.WhenAll(
            android.SendNewMessageSignalAsync(recipientUserId, senderUserId, conversationId, ct),
            iphone.SendAsync(recipientUserId, "newMessage", "Yeni mesajın var.", ct));

    // Birebir arama iPhone'da açılmıyor; çalan bildirim boşa olurdu.
    public Task SendIncomingCallSignalAsync(Guid recipientUserId, CancellationToken ct = default) =>
        android.SendIncomingCallSignalAsync(recipientUserId, ct);

    // Mola ve odak başlangıcını iPhone kendisi kurar (RoomAlarms); buradan da gitse iki kez çalardı.
    public Task SendPomodoroSignalAsync(Guid recipientUserId, bool planned, CancellationToken ct = default) =>
        Task.WhenAll(
            android.SendPomodoroSignalAsync(recipientUserId, planned, ct),
            planned ? iphone.SendAsync(recipientUserId, "pomodoro", "Pomodoro odasında planlı oturum var.", ct) : Task.CompletedTask);
}
