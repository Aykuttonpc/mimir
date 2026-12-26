using System.Net;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.Services.Push;

/// <summary>
/// iPhone bildirimi. ADR-017 gereği Apple'a kimden, hangi sohbetten olduğu ve içerik gitmez;
/// kapalı uygulama veri işaretiyle güvenilir uyanmadığından sabit bir metin gösterilir.
/// </summary>
public class ApnsDispatcher
{
    // Apple anahtarı 20-60 dakika arasında yenilenmiş ister.
    private static readonly TimeSpan TokenAge = TimeSpan.FromMinutes(40);
    private static readonly TimeSpan Expiry = TimeSpan.FromHours(12);

    private readonly IServiceScopeFactory _scopes;
    private readonly ILogger<ApnsDispatcher> _logger;
    private readonly HttpClient _http;
    private readonly ECDsa? _key;
    private readonly string _keyId = "";
    private readonly string _team;
    private readonly string _topic;
    private readonly Lock _gate = new();
    private (string Value, DateTimeOffset At) _token;

    public ApnsDispatcher(IServiceScopeFactory scopes, IConfiguration config, ILogger<ApnsDispatcher> logger)
        : this(scopes, config, logger, new SocketsHttpHandler { EnableMultipleHttp2Connections = true, PooledConnectionLifetime = TimeSpan.FromMinutes(30) }) { }

    public ApnsDispatcher(IServiceScopeFactory scopes, IConfiguration config, ILogger<ApnsDispatcher> logger, HttpMessageHandler handler)
    {
        _scopes = scopes;
        _logger = logger;
        _team = config["Apns:TeamId"] ?? "";
        _topic = config["Apns:Topic"] ?? "com.aykutcincik.mimir";
        _http = new HttpClient(handler)
        {
            BaseAddress = new Uri(config["Apns:Host"] ?? "https://api.push.apple.com"),
            DefaultRequestVersion = HttpVersion.Version20,
            DefaultVersionPolicy = HttpVersionPolicy.RequestVersionExact,
            Timeout = TimeSpan.FromSeconds(10),
        };

        var path = config["Apns:KeyPath"];
        if (string.IsNullOrWhiteSpace(path) || !File.Exists(path) || _team.Length == 0)
        {
            _logger.LogWarning("Apns ayarı eksik ya da anahtar dosyası yok — iPhone bildirimi kapalı");
            return;
        }
        try
        {
            var key = ECDsa.Create();
            key.ImportFromPem(File.ReadAllText(path));
            // Apple dosyayı AuthKey_<kimlik>.p8 adıyla verir.
            _keyId = config["Apns:KeyId"] ?? Path.GetFileNameWithoutExtension(path).Split('_')[^1];
            _key = key;
            _logger.LogInformation("iPhone bildirimi açık: {Topic}", _topic);
        }
        catch (Exception e) when (e is ArgumentException or CryptographicException or IOException or UnauthorizedAccessException)
        {
            _logger.LogError("Apns anahtarı okunamadı ({Error}) — iPhone bildirimi kapalı", e.GetType().Name);
        }
    }

    public async Task SendAsync(Guid user, string kind, string text, CancellationToken ct = default)
    {
        if (_key is null) return;
        try
        {
            using var scope = _scopes.CreateScope();
            var db = scope.ServiceProvider.GetRequiredService<MimirDbContext>();
            var tokens = await db.UserDeviceTokens
                .Where(t => t.UserId == user && t.Platform == DevicePlatform.Ios)
                .Select(t => t.FcmToken).ToListAsync(ct);
            if (tokens.Count == 0) return;

            var results = await Task.WhenAll(tokens.Select(t => SendOneAsync(t, kind, text, ct)));
            var dead = tokens.Where((_, i) => results[i]).ToList();
            if (dead.Count > 0)
                await db.UserDeviceTokens.Where(t => dead.Contains(t.FcmToken)).ExecuteDeleteAsync(ct);
        }
        catch (Exception e)
        {
            // Bildirim hatası mesaj kaydını bozmamalı.
            _logger.LogError(e, "iPhone bildirimi gönderilemedi");
        }
    }

    /// <returns> Adres artık geçersizse true. </returns>
    private async Task<bool> SendOneAsync(string token, string kind, string text, CancellationToken ct)
    {
        if (token.Length == 0 || !token.All(char.IsAsciiHexDigit)) return true;
        using var request = new HttpRequestMessage(HttpMethod.Post, $"/3/device/{token}")
        {
            Version = HttpVersion.Version20,
            VersionPolicy = HttpVersionPolicy.RequestVersionExact,
            Content = JsonContent.Create(new { aps = new { alert = new { title = "Mimir", body = text }, sound = "default" } }),
        };
        request.Headers.Authorization = new AuthenticationHeaderValue("bearer", ProviderToken());
        request.Headers.Add("apns-topic", _topic);
        request.Headers.Add("apns-push-type", "alert");
        request.Headers.Add("apns-priority", "10");
        request.Headers.Add("apns-expiration", (DateTimeOffset.UtcNow + Expiry).ToUnixTimeSeconds().ToString());
        // Aynı metin üst üste yığılmasın, sonuncusu kalsın.
        request.Headers.Add("apns-collapse-id", kind);

        try
        {
            using var response = await _http.SendAsync(request, ct);
            if (response.IsSuccessStatusCode) return false;
            var reason = Reason(await response.Content.ReadAsStringAsync(ct));
            if (response.StatusCode == HttpStatusCode.Gone || reason is "BadDeviceToken" or "Unregistered") return true;
            _logger.LogWarning("iPhone bildirimi reddedildi: {Status} {Reason}", (int)response.StatusCode, reason);
        }
        catch (Exception e) when (e is HttpRequestException or TaskCanceledException)
        {
            _logger.LogWarning("Apple'a ulaşılamadı: {Error}", e.GetType().Name);
        }
        return false;
    }

    private static string? Reason(string body)
    {
        try
        {
            using var doc = JsonDocument.Parse(body);
            return doc.RootElement.TryGetProperty("reason", out var r) ? r.GetString() : null;
        }
        catch (JsonException) { return null; }
    }

    private string ProviderToken()
    {
        lock (_gate)
        {
            var now = DateTimeOffset.UtcNow;
            if (_token.Value is not null && now - _token.At < TokenAge) return _token.Value;
            var head = Part(new { alg = "ES256", kid = _keyId });
            var claims = Part(new { iss = _team, iat = now.ToUnixTimeSeconds() });
            var signature = _key!.SignData(Encoding.ASCII.GetBytes($"{head}.{claims}"), HashAlgorithmName.SHA256);
            _token = ($"{head}.{claims}.{Encode(signature)}", now);
            return _token.Value;
        }
    }

    private static string Part(object value) => Encode(JsonSerializer.SerializeToUtf8Bytes(value));
    private static string Encode(byte[] bytes) => Convert.ToBase64String(bytes).TrimEnd('=').Replace('+', '-').Replace('/', '_');
}
