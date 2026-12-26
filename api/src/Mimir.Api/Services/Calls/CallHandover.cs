using System.Text.Json;
using Mimir.Api.Contracts;
using Mimir.Api.Services.Security;
using StackExchange.Redis;

namespace Mimir.Api.Services.Calls;

/// <summary>
/// Süren aramaların listesini yeniden başlayan sunucuya devreder; liste kaybolursa istemciler bütün
/// bağlantılarını kapatıp baştan katılır. Şifreli yazılır, okunan silinir, okunmayan bir dakikada düşer.
/// </summary>
public class CallHandover(
    GroupCallService calls, IConnectionMultiplexer redis, IMessageCrypto crypto, ILogger<CallHandover> logger) : IHostedLifecycleService
{
    private const string Key = "call:handover";
    private static readonly TimeSpan Lifetime = TimeSpan.FromSeconds(60);
    private static readonly TimeSpan Patience = TimeSpan.FromSeconds(2);

    /// <summary> Web sunucusundan önce kaydedildiği için istek kabul edilmeden biter. </summary>
    public Task StartAsync(CancellationToken ct) => TryAsync(async () =>
    {
        byte[]? raw = await redis.GetDatabase().StringGetDeleteAsync(Key).WaitAsync(Patience, ct);
        if (raw is null) return;
        var json = crypto.Decrypt(raw[..12], raw[28..], raw[12..28]);
        calls.Restore(JsonSerializer.Deserialize<Dictionary<Guid, List<GroupCallParticipantDto>>>(json)!);
    });

    // Kapanış uzarsa süreç öldürülür; ilk kayıt bunun içindir, ikincisi son hâli yazar.
    public Task StoppingAsync(CancellationToken ct) => SaveAsync();
    public Task StopAsync(CancellationToken ct) => SaveAsync();

    public Task StartingAsync(CancellationToken ct) => Task.CompletedTask;
    public Task StartedAsync(CancellationToken ct) => Task.CompletedTask;
    public Task StoppedAsync(CancellationToken ct) => Task.CompletedTask;

    private Task SaveAsync() => TryAsync(async () =>
    {
        var open = calls.Snapshot();
        var db = redis.GetDatabase();
        if (open.Count == 0)
        {
            await db.KeyDeleteAsync(Key).WaitAsync(Patience);
            return;
        }
        var cipher = crypto.Encrypt(JsonSerializer.Serialize(open));
        byte[] raw = [.. cipher.Iv, .. cipher.Tag, .. cipher.Ciphertext];
        await db.StringSetAsync(Key, raw, Lifetime).WaitAsync(Patience);
    });

    private async Task TryAsync(Func<Task> work)
    {
        try { await work(); }
        catch (Exception ex) { logger.LogWarning("Süren aramalar devredilemedi: {Error}", ex.GetType().Name); }
    }
}
