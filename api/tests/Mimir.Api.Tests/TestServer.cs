using System.Diagnostics;
using System.Net;
using System.Net.Sockets;
using System.Security.Cryptography;
using Microsoft.AspNetCore.SignalR;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.DependencyInjection.Extensions;
using Microsoft.Extensions.Hosting;
using Microsoft.Extensions.Logging;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Hubs;
using Mimir.Api.Services.Push;
using Mimir.Api.Services.Security;
using Npgsql;

namespace Mimir.Api.Tests;

/// <summary> Uyandırma servisinin yerine geçer: hiçbir yere istek atmaz, istenen kadar bekletir. </summary>
public sealed class SlowPush : IPushDispatcher
{
    private int _calls;
    public TimeSpan Delay { get; set; }
    public int Calls => _calls;

    private async Task WaitAsync(CancellationToken ct)
    {
        await Task.Delay(Delay, ct);
        Interlocked.Increment(ref _calls);
    }

    public Task SendNewMessageSignalAsync(Guid to, Guid from, Guid conversation, CancellationToken ct = default) => WaitAsync(ct);
    public Task SendIncomingCallSignalAsync(Guid to, CancellationToken ct = default) => WaitAsync(ct);
    public Task SendPomodoroSignalAsync(Guid to, bool planned, CancellationToken ct = default) => WaitAsync(ct);
}

/// <summary> Listeyi okumakla göndermek arasında iş parçacığının durdurulmasını taklit eder. </summary>
public sealed class PausingLifetime(ILogger<DefaultHubLifetimeManager<DmHub>> logger) : DefaultHubLifetimeManager<DmHub>(logger)
{
    public static bool Pausing { get; set; }

    public override Task SendGroupsAsync(IReadOnlyList<string> groups, string method, object?[] args, CancellationToken ct = default)
    {
        if (Pausing && method == "GroupCallChanged") Thread.Sleep(Random.Shared.Next(4));
        return base.SendGroupsAsync(groups, method, args, ct);
    }
}

/// <summary> Gerçek sunucuyu bu süreçte, kendi giriş noktasından ve gerçek yapılandırma yolundan çalıştırır. </summary>
public sealed class TestServer : IObserver<DiagnosticListener>, IObserver<KeyValuePair<string, object?>>, IDisposable
{
    private readonly string _database = Env("MIMIR_TEST_DB", "mimir_arama_sinama");
    private readonly string _redisDatabase = Env("MIMIR_TEST_REDIS_DB", "7");
    private readonly string _jwtKey = Secret(), _messageKey = Secret(), _turnSecret = Secret();
    private TaskCompletionSource<IHost> _built = new();
    private Task _running = Task.CompletedTask;
    private IHost? _host;

    public SlowLink Db { get; } = new(5433);
    public SlowLink Redis { get; } = new(6380);
    public SlowPush Push { get; } = new();
    public Uri Url { get; }
    public string PhotoDirectory { get; } = Directory.CreateTempSubdirectory("mimir-foto-sinama-").FullName;
    public string TurnSecret => _turnSecret;

    public TestServer()
    {
        if (_database is "mimir_dev" || !_database.All(c => c is >= 'a' and <= 'z' or '_'))
            throw new InvalidOperationException("Sınama kendi veritabanını silip kurar; ayrı bir ad verilmeli.");
        using (var probe = new TcpListener(IPAddress.Loopback, 0))
        {
            probe.Start();
            Url = new Uri($"http://127.0.0.1:{((IPEndPoint)probe.LocalEndpoint).Port}/");
        }
        DiagnosticListener.AllListeners.Subscribe(this);
    }

    private static string Env(string name, string fallback) => Environment.GetEnvironmentVariable(name) is { Length: > 0 } v ? v : fallback;
    private static string Secret() => Convert.ToBase64String(RandomNumberGenerator.GetBytes(32));

    public async Task CreateDatabaseAsync()
    {
        await AdminAsync($"DROP DATABASE IF EXISTS {_database} WITH (FORCE)");
        await AdminAsync($"CREATE DATABASE {_database}");
    }

    public Task DropDatabaseAsync() => AdminAsync($"DROP DATABASE IF EXISTS {_database} WITH (FORCE)");

    private static async Task AdminAsync(string sql)
    {
        await using var db = new NpgsqlConnection("Host=127.0.0.1;Port=5433;Database=mimir_dev;Username=mimir_dev;Pooling=false");
        await db.OpenAsync();
        await new NpgsqlCommand(sql, db).ExecuteNonQueryAsync();
    }

    public async Task StartAsync()
    {
        _built = new();
        var api = typeof(DmHub).Assembly;
        string[] args =
        [
            "--applicationName", api.GetName().Name!,
            "--contentRoot", AppContext.BaseDirectory,
            // Geliştirme ortamı kullanıcı sırlarını okurdu.
            "--environment", "Sinama",
            "--urls", Url.ToString(),
            $"--ConnectionStrings:Default=Host=127.0.0.1;Port={Db.Port};Database={_database};Username=mimir_dev;Maximum Pool Size=30",
            $"--Redis:ConnectionString=127.0.0.1:{Redis.Port},defaultDatabase={_redisDatabase}",
            $"--Jwt:Key={_jwtKey}", $"--Crypto:MessageKey={_messageKey}",
            $"--Photos:Directory={PhotoDirectory}", "--Photos:MinFreeBytes=1",
            $"--Admin:Networks={AdminTests.Vpn}/32",
            $"--Admin:MonitorUrl={AdminTests.Monitor}",
            "--Turn:Host=turn.invalid", $"--Turn:Secret={_turnSecret}",
            "--Serilog:MinimumLevel:Default=Error",
            "--Serilog:MinimumLevel:Override:Microsoft.AspNetCore=Fatal",
            "--Serilog:MinimumLevel:Override:Microsoft.AspNetCore.SignalR=Error",
            "--Serilog:MinimumLevel:Override:Serilog.AspNetCore.RequestLoggingMiddleware=Fatal",
        ];
        _running = Task.Factory.StartNew(() => api.EntryPoint!.Invoke(null, [args]), TaskCreationOptions.LongRunning);
        if (await Task.WhenAny(_built.Task, _running) == _running) await _running;
        _host = await _built.Task;

        using var http = new HttpClient();
        for (var i = 0; ; i++)
        {
            if (_running.IsCompleted) await _running;
            try
            {
                // /health Redis'i de yoklar; burada yalnızca istek kabul etmesi aranır.
                await http.GetAsync(new Uri(Url, "api/app/yok"));
                return;
            }
            catch (HttpRequestException) when (i < 300) { }
            await Task.Delay(100);
        }
    }

    /// <summary> Dağıtımdaki gibi düzgün kapanış. </summary>
    public async Task StopAsync()
    {
        // SIGTERM sunucuyu bizden önce kapatmış olabilir; veritabanı yine de silinmelidir.
        try { Service<IHostApplicationLifetime>().StopApplication(); }
        catch (ObjectDisposedException) { }
        await _running;
    }

    public T Service<T>() where T : notnull => _host!.Services.GetRequiredService<T>();

    public async Task<T> WithDbAsync<T>(Func<MimirDbContext, Task<T>> work)
    {
        using var scope = _host!.Services.CreateScope();
        return await work(scope.ServiceProvider.GetRequiredService<MimirDbContext>());
    }

    /// <summary> Hepsi birbiriyle arkadaş olan, aynı gruptaki yeni kullanıcılar; ilki grubun sahibi. </summary>
    public async Task<Room> RoomAsync(int people, int calling = -1, bool direct = false)
    {
        var users = Enumerable.Range(0, people).Select(_ => new User
        {
            Username = "u" + Guid.NewGuid().ToString("N")[..12],
            Email = Guid.NewGuid() + "@localhost",
            PasswordHash = "yok",
            Status = UserStatus.Active,
            FriendKey = Guid.NewGuid().ToString("N")[..12],
        }).ToList();
        var group = new Conversation { Type = direct ? ConversationType.Dm : ConversationType.Group, Name = direct ? null : "Sınama", CreatedById = users[0].Id };
        await WithDbAsync(async db =>
        {
            db.Users.AddRange(users);
            db.Conversations.Add(group);
            db.ConversationMembers.AddRange(users.Select((u, i) => new ConversationMember
            {
                ConversationId = group.Id,
                UserId = u.Id,
                Role = i == 0 ? ConversationMemberRole.Owner : ConversationMemberRole.Member,
            }));
            db.Friendships.AddRange(
                from a in users from b in users where users.IndexOf(a) < users.IndexOf(b)
                select new Friendship { RequesterId = a.Id, AddresseeId = b.Id, Status = FriendshipStatus.Accepted });
            return await db.SaveChangesAsync();
        });
        var jwt = Service<IJwtService>();
        var clients = users.ConvertAll(u => new Caller(Url, group.Id, u.Id, u.Username, jwt.IssueAccessToken(u).Value));
        await Task.WhenAll(clients.Take(calling < 0 ? people : calling).Select(c => c.ConnectAsync()));
        return new Room(group.Id, clients);
    }

    void IObserver<DiagnosticListener>.OnNext(DiagnosticListener listener)
    {
        if (listener.Name == "Microsoft.Extensions.Hosting") listener.Subscribe(this);
    }

    void IObserver<KeyValuePair<string, object?>>.OnNext(KeyValuePair<string, object?> ev)
    {
        if (ev is { Key: "HostBuilding", Value: IHostBuilder builder })
            builder.ConfigureServices((_, s) =>
            {
                s.Replace(ServiceDescriptor.Singleton<IPushDispatcher>(Push));
                s.Replace(ServiceDescriptor.Singleton<HubLifetimeManager<DmHub>, PausingLifetime>());
            });
        if (ev is { Key: "HostBuilt", Value: IHost host }) _built.TrySetResult(host);
    }

    void IObserver<DiagnosticListener>.OnCompleted() { }
    void IObserver<DiagnosticListener>.OnError(Exception error) { }
    void IObserver<KeyValuePair<string, object?>>.OnCompleted() { }
    void IObserver<KeyValuePair<string, object?>>.OnError(Exception error) { }

    public void Reset()
    {
        Db.Reset();
        Redis.Reset();
        Push.Delay = TimeSpan.Zero;
        PausingLifetime.Pausing = false;
    }

    public void Dispose()
    {
        Db.Dispose();
        Redis.Dispose();
        Directory.Delete(PhotoDirectory, recursive: true);
    }
}

public sealed record Room(Guid Id, List<Caller> People) : IDisposable
{
    public Caller this[int i] => People[i];
    public void Dispose() => People.ForEach(p => p.Dispose());
}
