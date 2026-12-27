namespace Mimir.Api.Services.Email;

public interface IEmailSender
{
    Task SendAsync(string toEmail, string subject, string body, CancellationToken ct = default);
}

/// <summary>
/// MVP mock — gerçek SMTP yerine log'a yazar. Sprint #2 sonu öncesi gerçek SMTP impl.
/// </summary>
public class ConsoleEmailSender : IEmailSender
{
    private readonly ILogger<ConsoleEmailSender> _logger;

    private readonly IHostEnvironment _environment;

    public ConsoleEmailSender(ILogger<ConsoleEmailSender> logger, IHostEnvironment environment)
    {
        _logger = logger;
        _environment = environment;
    }

    public Task SendAsync(string toEmail, string subject, string body, CancellationToken ct = default)
    {
        // Metinde doğrulama ve sıfırlama kodu olabilir; canlıda günlüğe girmez.
        if (!_environment.IsProduction())
            _logger.LogInformation("[MOCK EMAIL] {Subject}\n{Body}", subject, body);
        else
            _logger.LogWarning("Smtp:Host ayarlı değil, e-posta gönderilmedi.");
        return Task.CompletedTask;
    }
}
