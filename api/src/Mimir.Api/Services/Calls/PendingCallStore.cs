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

    private readonly IConnectionMultiplexer _redis;
    public PendingCallStore(IConnectionMultiplexer redis) => _redis = redis;

    private static string Key(Guid callee) => $"call:pending:{callee}";

    public Task SaveAsync(Guid callee, IncomingCallEvent offer) =>
        _redis.GetDatabase().StringSetAsync(Key(callee), JsonSerializer.Serialize(offer), Lifetime);

    public async Task<IncomingCallEvent?> FindAsync(Guid callee)
    {
        var raw = await _redis.GetDatabase().StringGetAsync(Key(callee));
        return raw.IsNullOrEmpty ? null : JsonSerializer.Deserialize<IncomingCallEvent>(raw.ToString());
    }

    /// <summary> Araya giren başka bir arayanın teklifini silmemek için arayan da eşleşmelidir. </summary>
    public async Task ClearAsync(Guid callee, Guid caller)
    {
        if ((await FindAsync(callee))?.CallerId == caller)
            await _redis.GetDatabase().KeyDeleteAsync(Key(callee));
    }
}
