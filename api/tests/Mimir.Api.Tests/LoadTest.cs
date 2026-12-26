using System.Collections.Concurrent;
using System.Diagnostics;

namespace Mimir.Api.Tests;

/// <summary>
/// Sekiz kişilik odalar: herkes aynı anda girer, çiftler teklif/cevap ve durum değiştirir, kameralar açılıp kapanır.
/// Gecikme isteğin yola çıkışından alıcının olayı okumasına kadardır; istemciler de aynı süreçte çalışır.
/// </summary>
public sealed class LoadTest(TestServer server)
{
    private const int People = 8;

    public async Task RunAsync(int rooms)
    {
        await RunAsync("ısınma", 4);
        await RunAsync("normal", rooms);
        server.Db.Delay = TimeSpan.FromMilliseconds(20);
        server.Db.Jitter = TimeSpan.FromMilliseconds(20);
        await RunAsync("yavaş veritabanı (+20-40 ms)", rooms);
        server.Reset();
        server.Push.Delay = TimeSpan.FromMilliseconds(150);
        await RunAsync("yavaş uyandırma (150 ms)", rooms);
        server.Reset();
    }

    private async Task RunAsync(string label, int count)
    {
        var (db, jitter) = (server.Db.Delay, server.Db.Jitter);
        server.Db.Reset();
        var all = new List<Room>();
        for (var i = 0; i < count; i++) all.Add(await server.RoomAsync(People));
        (server.Db.Delay, server.Db.Jitter) = (db, jitter);

        ConcurrentBag<double> signal = [], join = [], beat = [], camera = [];
        ConcurrentDictionary<string, long> sent = new();
        var refused = 0;
        var wrong = 0;
        foreach (var p in all.SelectMany(r => r.People))
        {
            var lastCount = 0;
            p.OnEvent = e =>
            {
                if (e.Name == "GroupCallSignal")
                {
                    var tag = ((string)e.Body["payload"]!).Substring(11, 32);
                    if (sent.TryRemove(tag, out var at)) signal.Add(Stopwatch.GetElapsedTime(at, e.At).TotalMilliseconds);
                }
                else if (e.Name == "GroupCallChanged")
                {
                    // Kimse çıkmadığı için liste kısalamaz.
                    var now = e.Body["participants"]!.AsArray().Count;
                    if (now < lastCount) Interlocked.Increment(ref wrong);
                    lastCount = now;
                }
            };
        }

        async Task Signal(Caller from, Caller to, int size)
        {
            var tag = Guid.NewGuid().ToString("N");
            sent[tag] = Stopwatch.GetTimestamp();
            if (!(await from.SignalAsync(to.Session, "mimir-e2ee:" + tag + new string('A', size))).Ok) Interlocked.Increment(ref refused);
        }
        async Task Beat(Caller p, bool cam, ConcurrentBag<double> into)
        {
            var r = await p.BeatAsync(camera: cam);
            into.Add(r.Took.TotalMilliseconds);
            if (!r.Ok) Interlocked.Increment(ref refused);
        }

        var clock = Stopwatch.StartNew();
        await Task.WhenAll(all.Select(async (room, index) =>
        {
            await Task.Delay(index * 2000 / count);
            await Task.WhenAll(room.People.Select(async p =>
            {
                var r = await p.JoinAsync();
                join.Add(r.Took.TotalMilliseconds);
                if (!r.Ok) Interlocked.Increment(ref refused);
            }));
            var pairs = (from i in Enumerable.Range(0, People) from j in Enumerable.Range(i + 1, People - i - 1) select (room[i], room[j])).ToList();
            await Task.WhenAll(pairs.Select(async p => { await Signal(p.Item1, p.Item2, 12_000); await Signal(p.Item2, p.Item1, 12_000); }));
            for (var tick = 0; tick < 5; tick++)
            {
                await Task.WhenAll(room.People.Select((p, i) => Beat(p, i < 4 && tick % 2 == 0, i < 4 ? camera : beat)));
                await Task.WhenAll(pairs.SelectMany(p => new[] { Signal(p.Item1, p.Item2, 700), Signal(p.Item2, p.Item1, 700) }));
                await Task.Delay(400);
            }
        }));
        await Task.Delay(1000);
        if (label != "ısınma")
        {
            Console.WriteLine($"{label}: {count} oda, {count * People} kişi, {clock.Elapsed.TotalSeconds:0.0} sn, taşınan sinyal {signal.Count}, kaybolan {sent.Count}, reddedilen {refused}, geriye giden liste {wrong}");
            Print("sinyal", signal);
            Print("katılım", join);
            Print("yenileme", beat);
            Print("kamera aç/kapat", camera);
        }
        all.ForEach(r => r.Dispose());
        await Task.Delay(500);
    }

    private static void Print(string name, ConcurrentBag<double> values)
    {
        var v = values.Order().ToList();
        double At(double q) => v[Math.Min(v.Count - 1, (int)(v.Count * q))];
        Console.WriteLine($"  {name,-16} p50 {At(.5),7:0.0}  p95 {At(.95),7:0.0}  p99 {At(.99),7:0.0}  en çok {v[^1],7:0.0} ms  ({v.Count})");
    }
}
