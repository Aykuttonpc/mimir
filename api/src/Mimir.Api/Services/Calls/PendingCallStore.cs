using System.Text.Json;
using Mimir.Api.Contracts;
using StackExchange.Redis;

namespace Mimir.Api.Services.Calls;

/// <summary>
/// Cevaplanmamış arama tekliflerini kısa süre tutar: uyandırma işareti yalnızca "bak" der,
/// telefon şifreli teklifi buradan alır.
/// </summary>
public class PendingCallStore
{
    private static readonly TimeSpan Lifetime = TimeSpan.FromSeconds(60);

    private static readonly TimeSpan Patience = TimeSpan.FromSeconds(1);

    private readonly IConnectionMultiplexer _redis;
    private readonly ILogger<PendingCallStore> _logger;
    public PendingCallStore(IConnectionMultiplexer redis, ILogger<PendingCallStore> logger) { _redis = redis; _logger = logger; }

    private static string Key(Guid callee) => $"call:pending:{callee}";

    public Task SaveAsync(Guid callee, IncomingCallEvent offer) => TryAsync(
        _redis.GetDatabase().StringSetAsync(Key(callee), JsonSerializer.Serialize(offer), Lifetime));

    public async Task<IncomingCallEvent?> FindAsync(Guid callee)
    {
        var raw = await _redis.GetDatabase().StringGetAsync(Key(callee));
        return raw.IsNullOrEmpty ? null : JsonSerializer.Deserialize<IncomingCallEvent>(raw.ToString());
    }

    /// <summary> Araya giren başka bir arayanın teklifini silmemek için arayan da eşleşmelidir. </summary>
    public Task ClearAsync(Guid callee, Guid caller) => TryAsync(ClearIfFromAsync(callee, caller));

    private async Task ClearIfFromAsync(Guid callee, Guid caller)
    {
        var db = _redis.GetDatabase();
        var raw = await db.StringGetAsync(Key(callee));
        if (raw.IsNullOrEmpty || JsonSerializer.Deserialize<IncomingCallEvent>(raw.ToString())?.CallerId != caller) return;
        var same = db.CreateTransaction();
        same.AddCondition(Condition.StringEqual(Key(callee), raw));
        _ = same.KeyDeleteAsync(Key(callee));
        await same.ExecuteAsync();
    }

    // Kayıt yalnızca uyuyan telefon içindir; Redis duruyorsa açık cihazların araması beklemesin.
    private async Task TryAsync(Task work)
    {
        try { await work.WaitAsync(Patience); }
        catch (Exception ex) when (ex is TimeoutException or RedisException)
        {
            _logger.LogWarning("Bekleyen arama teklifi güncellenemedi: {Error}", ex.GetType().Name);
        }
    }
}
