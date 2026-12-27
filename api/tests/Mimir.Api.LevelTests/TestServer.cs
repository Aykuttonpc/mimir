using System.Diagnostics;
using System.Net;
using System.Net.Http.Headers;
using System.Net.Http.Json;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Hosting;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Services.Security;
using Npgsql;

namespace Mimir.Api.LevelTests;

/// <summary> Gerçek sunucuyu bu süreçte, kendi giriş noktasından ve ayrı bir veritabanıyla çalıştırır. </summary>
public sealed class TestServer : IObserver<DiagnosticListener>, IObserver<KeyValuePair<string, object?>>
{
    // Aynı makinede ikinci bir kopya kendi veritabanıyla çalışabilsin.
    private static readonly string Database = (Environment.GetEnvironmentVariable("MIMIR_TEST_DB") ?? "mimir_seviye") + "_sinama";
    private readonly TaskCompletionSource<IHost> _built = new();
    private readonly HttpClient _http;
    private readonly string _url;
    private Task _running = Task.CompletedTask;
    private readonly MailLog _log = new(Console.Out);
    private IHost? _host;

    public TestServer()
    {
        using var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        _url = $"http://127.0.0.1:{((IPEndPoint)probe.LocalEndpoint).Port}/";
        _http = new HttpClient { BaseAddress = new Uri(_url) };
        _http.DefaultRequestHeaders.Add("X-App-Version", "99.0.0");
        _http.DefaultRequestHeaders.Add("X-App-Platform", "desktop");
        Console.SetOut(_log);
        DiagnosticListener.AllListeners.Subscribe(this);
    }

    public async Task CreateDatabaseAsync()
    {
        await DropDatabaseAsync();
        await AdminAsync($"CREATE DATABASE {Database}");
    }

    public Task DropDatabaseAsync() => AdminAsync($"DROP DATABASE IF EXISTS {Database} WITH (FORCE)");

    private static async Task AdminAsync(string sql)
    {
        await using var db = new NpgsqlConnection("Host=127.0.0.1;Port=5433;Database=mimir_dev;Username=mimir_dev;Pooling=false");
        await db.OpenAsync();
        await new NpgsqlCommand(sql, db).ExecuteNonQueryAsync();
    }

    public async Task StartAsync()
    {
        static string Secret() => Convert.ToBase64String(RandomNumberGenerator.GetBytes(32));
        var api = typeof(MimirDbContext).Assembly;
        string[] args =
        [
            "--applicationName", api.GetName().Name!,
            "--contentRoot", AppContext.BaseDirectory,
            // Geliştirme ortamı kullanıcı sırlarını okurdu.
            "--environment", "Sinama",
            "--urls", _url,
            $"--ConnectionStrings:Default=Host=127.0.0.1;Port=5433;Database={Database};Username=mimir_dev;Maximum Pool Size=20",
            $"--Redis:ConnectionString=127.0.0.1:6380,defaultDatabase={Environment.GetEnvironmentVariable("MIMIR_TEST_REDIS_DB") ?? "6"}",
            $"--Jwt:Key={Secret()}", $"--Crypto:MessageKey={Secret()}",
            "--Serilog:MinimumLevel:Default=Error",
            // SMTP ayarı yokken posta günlüğe yazılır; sınama kodu oradan okur.
            "--Serilog:MinimumLevel:Override:Mimir.Api.Services.Email=Information",
            "--Serilog:MinimumLevel:Override:Microsoft.AspNetCore=Fatal",
            "--Serilog:MinimumLevel:Override:Microsoft.EntityFrameworkCore=Error",
        ];
        _running = Task.Factory.StartNew(() => api.EntryPoint!.Invoke(null, [args]), TaskCreationOptions.LongRunning);
        if (await Task.WhenAny(_built.Task, _running) == _running) await _running;
        _host = await _built.Task;
        for (var i = 0; ; i++)
        {
            if (_running.IsCompleted) await _running;
            try
            {
                await _http.GetAsync("api/app/yok");
                return;
            }
            catch (HttpRequestException) when (i < 300) { await Task.Delay(100); }
        }
    }

    public async Task StopAsync()
    {
        _host?.Services.GetRequiredService<IHostApplicationLifetime>().StopApplication();
        await _running;
    }

    public async Task<T> InScopeAsync<T>(Func<IServiceProvider, Task<T>> work)
    {
        using var scope = _host!.Services.CreateScope();
        return await work(scope.ServiceProvider);
    }

    public Task<HttpResponseMessage> PostAsync(string path, object body) => _http.PostAsJsonAsync(path, body);
    public Task<HttpResponseMessage> GetAsync(string path) => _http.GetAsync(path);

    /// <summary> Kişiye giden postalarda metnin kaç kez geçtiği. </summary>
    public int Mails(string username, string text) => Regex.Count(_log.Text, $@"Merhaba {username},(?:(?!Merhaba ).)*?{Regex.Escape(text)}", RegexOptions.Singleline);

    /// <summary> Kişiye giden son şifre yenileme kodu. </summary>
    public string? LastCode(string username)
    {
        var mails = _log.Text;
        var match = Regex.Match(mails, $@"Merhaba {username},\s+Şifre yenileme kodun: (\d{{8}})", RegexOptions.RightToLeft);
        return match.Success ? match.Groups[1].Value : null;
    }

    public async Task<User> UserAsync()
    {
        var user = new User
        {
            Username = "u" + Guid.NewGuid().ToString("N")[..12], Email = Guid.NewGuid() + "@localhost",
            PasswordHash = "yok", Status = UserStatus.Active, FriendKey = Guid.NewGuid().ToString("N")[..12],
        };
        await InScopeAsync(async s =>
        {
            var db = s.GetRequiredService<MimirDbContext>();
            db.Users.Add(user);
            return await db.SaveChangesAsync();
        });
        return user;
    }

    /// <summary> İlk üye grubun sahibidir. </summary>
    public async Task<Guid> RoomAsync(int weeklyGoal, params User[] members)
    {
        var group = new Conversation { Type = ConversationType.Group, Name = "Sınama", CreatedById = members[0].Id, IsPomodoro = true };
        await InScopeAsync(async s =>
        {
            var db = s.GetRequiredService<MimirDbContext>();
            db.Conversations.Add(group);
            db.PomodoroRooms.Add(new PomodoroRoom { ConversationId = group.Id, WeeklyGoalMinutes = weeklyGoal });
            db.ConversationMembers.AddRange(members.Select((u, i) => new ConversationMember
            {
                ConversationId = group.Id, UserId = u.Id, Role = i == 0 ? ConversationMemberRole.Owner : ConversationMemberRole.Member,
            }));
            return await db.SaveChangesAsync();
        });
        return group.Id;
    }

    public async Task<(int Status, JsonElement Body)> CallAsync(User user, HttpMethod method, string path, object? body = null, Guid? device = null)
    {
        var jwt = await InScopeAsync(s => Task.FromResult(s.GetRequiredService<IJwtService>().IssueAccessToken(user).Value));
        using var request = new HttpRequestMessage(method, path.StartsWith("api/") ? path : "api/pomodoro/" + path);
        request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", jwt);
        if (device is not null) request.Headers.Add("X-Device-Id", device.ToString());
        if (body is not null) request.Content = JsonContent.Create(body);
        using var reply = await _http.SendAsync(request);
        var text = await reply.Content.ReadAsStringAsync();
        return ((int)reply.StatusCode, text is ['{' or '[', ..] ? JsonDocument.Parse(text).RootElement : default);
    }

    void IObserver<DiagnosticListener>.OnNext(DiagnosticListener listener)
    {
        if (listener.Name == "Microsoft.Extensions.Hosting") listener.Subscribe(this);
    }

    void IObserver<KeyValuePair<string, object?>>.OnNext(KeyValuePair<string, object?> ev)
    {
        if (ev is { Key: "HostBuilt", Value: IHost host }) _built.TrySetResult(host);
    }

    void IObserver<DiagnosticListener>.OnCompleted() { }
    void IObserver<DiagnosticListener>.OnError(Exception error) { }
    void IObserver<KeyValuePair<string, object?>>.OnCompleted() { }
    void IObserver<KeyValuePair<string, object?>>.OnError(Exception error) { }
}

public sealed class CheckFailed(string message) : Exception(message);

/// <summary> Sunucunun günlüğe yazdığı postaları tutar, sınama satırlarını ekrana geçirir. </summary>
internal sealed class MailLog(TextWriter screen) : TextWriter
{
    private readonly StringBuilder _text = new();
    public override Encoding Encoding => screen.Encoding;
    public string Text { get { lock (_text) return _text.ToString(); } }
    public override void Write(char value) { lock (_text) _text.Append(value); }
    public override void Write(string? value) { lock (_text) _text.Append(value); }
    public override void WriteLine(string? value) => screen.WriteLine(value);
}
