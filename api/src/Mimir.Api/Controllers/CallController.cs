using System.Security.Claims;
using System.Security.Cryptography;
using System.Text;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;
using Mimir.Api.Contracts;
using Mimir.Api.Services.Calls;

namespace Mimir.Api.Controllers;

/// <summary>
/// Sprint #12 — WebRTC voice call.
/// TURN credentials HMAC-time-limited (coturn `use-auth-secret` ile uyumlu).
/// Kullanıcı /api/call/turn-credentials çağırır → 12 saatlik TURN urls + creds döner.
/// Her arama öncesi yeni token (replay-attack koruması).
/// </summary>
[ApiController]
[Route("api/call")]
[Authorize]
public class CallController : ControllerBase
{
    private readonly IConfiguration _config;
    private readonly PendingCallStore _calls;
    private readonly GroupCallService _open;
    public CallController(IConfiguration config, PendingCallStore calls, GroupCallService open) { _config = config; _calls = calls; _open = open; }

    // GET /api/call/pending — uyandırılan telefon cevaplanmamış şifreli teklifi alır
    [HttpGet("pending")]
    public async Task<IActionResult> Pending()
    {
        if (!Guid.TryParse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub"), out var me))
            return Unauthorized();
        return await _calls.FindAsync(me) is { } offer ? Ok(offer) : NoContent();
    }

    // GET /api/call/ringing — açılan ya da uyandırılan uygulama şu anda kimin aradığını sorar
    [HttpGet("ringing")]
    public IActionResult Ringing() =>
        Guid.TryParse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub"), out var me)
            ? Ok(_open.RingingFor(me)) : Unauthorized();

    [HttpGet("turn-credentials")]
    public IActionResult GetTurnCredentials()
    {
        var secret = _config["Turn:Secret"];
        var realm = _config["Turn:Realm"] ?? "mimir";
        var host = _config["Turn:Host"] ?? "";

        if (string.IsNullOrWhiteSpace(secret) || string.IsNullOrWhiteSpace(host))
        {
            // TURN yapılandırılmadıysa boş döner — mobile P2P-only mod'a düşer (NAT bypass başarısız olursa arama kurulamaz).
            return Ok(new TurnCredentialsDto(
                Urls: new List<string>(),
                Username: "",
                Credential: "",
                ExpiresAt: 0
            ));
        }

        var userId = User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub") ?? "anon";

        // coturn TURN REST API: username = "<unix-expiry-ts>:<ad>", password = base64(HMAC-SHA1(secret, username))
        // İstemci bilgiyi arama başında bir kez alır; ağ değişince kurulan yeni bağlantıda süresi dolmuş olmasın.
        var expiresAt = DateTimeOffset.UtcNow.AddHours(12).ToUnixTimeSeconds();
        // Aktarma sunucusu bu adı IP ile birlikte günlüğe yazar; kullanıcı kimliği orada görünmesin.
        var alias = Convert.ToHexString(HMACSHA256.HashData(Encoding.UTF8.GetBytes(secret), Encoding.UTF8.GetBytes($"turn-ad:{userId}")))[..24];
        var username = $"{expiresAt}:{alias}";

        using var hmac = new HMACSHA1(Encoding.UTF8.GetBytes(secret));
        var hash = hmac.ComputeHash(Encoding.UTF8.GetBytes(username));
        var credential = Convert.ToBase64String(hash);

        return Ok(new TurnCredentialsDto(
            Urls: new List<string>
            {
                $"stun:{host}:3478",
                $"turn:{host}:3478?transport=udp",
                $"turn:{host}:3478?transport=tcp",
            },
            Username: username,
            Credential: credential,
            ExpiresAt: expiresAt
        ));
    }
}
