using Mimir.Api.Services.Email;

namespace Mimir.Api.Services.Pomodoro;

/// <summary> Oda postaları; posta sunucusu geçici olarak yanıt vermezse yeniden dener. </summary>
public class RoomMail(IEmailSender mail, IHostApplicationLifetime life, ILogger<RoomMail> logger)
{
    private static readonly TimeSpan[] Retries = [TimeSpan.FromMinutes(1), TimeSpan.FromMinutes(10)];

    /// <summary> Beklemez: posta sunucusu yavaşken düğmeye basan kişi beklemesin. </summary>
    public void Post(IEnumerable<(string Name, string Email)> people, string subject, string body)
    {
        foreach (var (name, email) in people) _ = SendAsync(email, subject, $"Merhaba {name},\n\n{body}\n\n— Mimir", life.ApplicationStopping);
    }

    public async Task SendAsync(string to, string subject, string body, CancellationToken ct)
    {
        for (var attempt = 0; ; attempt++)
        {
            try
            {
                await mail.SendAsync(to, subject, body, ct);
                return;
            }
            catch (Exception ex) when (ex is not OperationCanceledException)
            {
                logger.LogWarning(ex, "Oda postası gönderilemedi, deneme {Attempt}", attempt + 1);
                if (attempt == Retries.Length) return;
            }
            await Task.Delay(Retries[attempt], ct);
        }
    }
}
