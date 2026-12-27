using Microsoft.EntityFrameworkCore;
using Mimir.Api.Data;

namespace Mimir.Api.Services.Conversations;

/// <summary>
/// Teslim alınmayan mesajlar sunucuda süresiz beklemez: belirli süreden eski kuyruk
/// kayıtları ve bekleyeni kalmayan mesajlar silinir.
/// </summary>
public class MessagePurgeService : BackgroundService
{
    public static readonly TimeSpan MaxWait = TimeSpan.FromDays(30);

    /// <summary> Uygulama her açılışta kaydını yeniler; bu kadar görünmeyen cihaz silinmiş sayılır. </summary>
    public static readonly TimeSpan DeviceIdle = TimeSpan.FromDays(90);
    public static readonly TimeSpan KeyPackageAge = TimeSpan.FromDays(60);
    private static readonly TimeSpan Interval = TimeSpan.FromHours(1);

    private readonly IServiceScopeFactory _scopes;
    private readonly ILogger<MessagePurgeService> _logger;

    public MessagePurgeService(IServiceScopeFactory scopes, ILogger<MessagePurgeService> logger)
    {
        _scopes = scopes;
        _logger = logger;
    }

    protected override async Task ExecuteAsync(CancellationToken stoppingToken)
    {
        while (!stoppingToken.IsCancellationRequested)
        {
            try
            {
                using var scope = _scopes.CreateScope();
                var db = scope.ServiceProvider.GetRequiredService<MimirDbContext>();
                var cutoff = DateTime.UtcNow - MaxWait;
                await db.MessageDeliveries.Where(d => d.QueuedAt < cutoff).ExecuteDeleteAsync(stoppingToken);
                var idle = DateTime.UtcNow - DeviceIdle;
                await db.CryptoDevices.Where(d => d.LastSeenAt < idle).ExecuteDeleteAsync(stoppingToken);
                var removed = await db.Messages
                    .Where(m => !db.MessageDeliveries.Any(d => d.MessageId == m.Id))
                    .ExecuteDeleteAsync(stoppingToken);
                await db.MlsCommits.Where(c => c.CreatedAt < idle).ExecuteDeleteAsync(stoppingToken);
                await db.MlsWelcomes
                    .Where(w => !db.MlsWelcomeTargets.Any(t => t.WelcomeId == w.Id))
                    .ExecuteDeleteAsync(stoppingToken);
                // İstemci paketlerini 90 günde siler; daha eskisiyle eklenen cihaz daveti açamazdı.
                var expired = DateTime.UtcNow - KeyPackageAge;
                await db.MlsKeyPackages.Where(p => !p.LastResort && p.CreatedAt < expired)
                    .ExecuteDeleteAsync(stoppingToken);
                if (removed > 0) _logger.LogInformation("Bekleyeni kalmayan mesajlar silindi: {Count}", removed);
            }
            catch (Exception ex) when (ex is not OperationCanceledException)
            {
                _logger.LogError(ex, "Mesaj temizliği başarısız");
            }

            try { await Task.Delay(Interval, stoppingToken); }
            catch (OperationCanceledException) { break; }
        }
    }
}
