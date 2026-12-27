using Mimir.Api.Data;

namespace Mimir.Api.Services.Photos;

/// <summary> Yetim fotoğrafları saatte bir siler. </summary>
public class PhotoPurgeService(IServiceScopeFactory scopes, PhotoStore photos, ILogger<PhotoPurgeService> logger) : BackgroundService
{
    protected override async Task ExecuteAsync(CancellationToken stoppingToken)
    {
        while (!stoppingToken.IsCancellationRequested)
        {
            try
            {
                using var scope = scopes.CreateScope();
                await photos.SweepAsync(scope.ServiceProvider.GetRequiredService<MimirDbContext>(), stoppingToken);
            }
            catch (Exception ex) when (ex is not OperationCanceledException)
            {
                logger.LogError(ex, "Fotoğraf temizliği başarısız");
            }

            try { await Task.Delay(TimeSpan.FromHours(1), stoppingToken); }
            catch (OperationCanceledException) { break; }
        }
    }
}
