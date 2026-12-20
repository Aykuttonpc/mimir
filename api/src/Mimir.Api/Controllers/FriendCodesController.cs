using System.Security.Claims;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;
using Microsoft.AspNetCore.RateLimiting;
using Microsoft.AspNetCore.SignalR;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Hubs;
using Mimir.Api.Services.Security;

namespace Mimir.Api.Controllers;

/// <summary>
/// Tek kullanımlık arkadaş kodları: QR (yüz yüze) ve bağlantı (uzaktan).
/// </summary>
[ApiController]
[Route("api/friends/codes")]
[Authorize]
public class FriendCodesController : ControllerBase
{
    private static readonly TimeSpan QrLifetime = TimeSpan.FromMinutes(5);
    private static readonly TimeSpan LinkLifetime = TimeSpan.FromHours(24);
    private const int MaxActiveLinkCodes = 10;

    private readonly MimirDbContext _db;
    private readonly TokenGenerator _tokens;
    private readonly IHubContext<DmHub> _hub;
    private readonly string _publicBaseUrl;

    public FriendCodesController(
        MimirDbContext db, TokenGenerator tokens, IHubContext<DmHub> hub, IConfiguration config)
    {
        _db = db;
        _tokens = tokens;
        _hub = hub;
        _publicBaseUrl = (config["PublicBaseUrl"] ?? "").TrimEnd('/');
    }

    private Guid CurrentUserId =>
        Guid.TryParse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub"), out var id)
            ? id : throw new InvalidOperationException("user_id_missing");

    // POST /api/friends/codes — yeni kod üret
    [HttpPost]
    [EnableRateLimiting("friend-code-create")]
    public async Task<IActionResult> Create([FromBody] CreateFriendCodeRequest req, CancellationToken ct)
    {
        if (!Enum.TryParse<FriendCodeKind>(req.Kind, ignoreCase: true, out var kind) || !Enum.IsDefined(kind))
            return BadRequest(new { error = "invalid_kind" });

        var me = CurrentUserId;
        var now = DateTime.UtcNow;

        if (kind == FriendCodeKind.Qr)
        {
            // Ekranda tek QR olur: yenisi üretilince eskisi (ekran görüntüsü dahil) geçersizleşir.
            await _db.FriendCodes
                .Where(c => c.IssuerId == me && c.Kind == FriendCodeKind.Qr
                            && c.RedeemedByUserId == null && c.ExpiresAt > now)
                .ExecuteUpdateAsync(s => s.SetProperty(c => c.ExpiresAt, now), ct);
        }
        else
        {
            var active = await _db.FriendCodes.CountAsync(c =>
                c.IssuerId == me && c.Kind == FriendCodeKind.Link
                && c.RedeemedByUserId == null && c.ExpiresAt > now, ct);
            if (active >= MaxActiveLinkCodes)
                return BadRequest(new { error = "too_many_active_codes" });
        }

        var code = _tokens.GenerateUrlSafeToken();
        var entity = new FriendCode
        {
            CodeHash = _tokens.Sha256Hex(code),
            IssuerId = me,
            Kind = kind,
            CreatedAt = now,
            ExpiresAt = now + (kind == FriendCodeKind.Qr ? QrLifetime : LinkLifetime),
        };
        _db.FriendCodes.Add(entity);
        await _db.SaveChangesAsync(ct);

        return Ok(new FriendCodeDto(code, $"{_publicBaseUrl}/a/{code}", kind.ToString(), entity.ExpiresAt));
    }

    // POST /api/friends/codes/redeem — okutulan/açılan kodu kullan
    [HttpPost("redeem")]
    [EnableRateLimiting("friend-code-redeem")]
    public async Task<IActionResult> Redeem([FromBody] RedeemFriendCodeRequest req, CancellationToken ct)
    {
        var me = CurrentUserId;
        var now = DateTime.UtcNow;
        var hash = _tokens.Sha256Hex(req.Code.Trim());

        var code = await _db.FriendCodes.AsNoTracking().FirstOrDefaultAsync(
            c => c.CodeHash == hash && c.RedeemedByUserId == null && c.ExpiresAt > now, ct);
        if (code is null) return NotFound(new { error = "code_invalid_or_expired" });
        if (code.IssuerId == me) return BadRequest(new { error = "cannot_friend_self" });

        var issuer = await _db.Users.AsNoTracking()
            .Where(u => u.Id == code.IssuerId && u.Status == UserStatus.Active)
            .Select(u => new { u.Id, u.Username })
            .FirstOrDefaultAsync(ct);
        if (issuer is null) return NotFound(new { error = "code_invalid_or_expired" });

        await using var tx = await _db.Database.BeginTransactionAsync(ct);

        var existing = await _db.Friendships.FirstOrDefaultAsync(f =>
            (f.RequesterId == me && f.AddresseeId == issuer.Id) ||
            (f.RequesterId == issuer.Id && f.AddresseeId == me), ct);
        if (existing?.Status == FriendshipStatus.Accepted)
            return BadRequest(new { error = "already_friends" });
        if (existing?.Status == FriendshipStatus.Blocked)
            return Forbid();

        // Koşullu güncelleme: aynı kodu eşzamanlı iki istek kullanamaz.
        var claimed = await _db.FriendCodes
            .Where(c => c.Id == code.Id && c.RedeemedByUserId == null && c.ExpiresAt > now)
            .ExecuteUpdateAsync(s => s
                .SetProperty(c => c.RedeemedByUserId, me)
                .SetProperty(c => c.RedeemedAt, now), ct);
        if (claimed == 0) return NotFound(new { error = "code_invalid_or_expired" });

        // QR'da iki taraf yan yana; ayrıca üreten zaten bana istek atmışsa iki taraf da istiyor demektir.
        var issuerAlreadyAskedMe =
            existing is { Status: FriendshipStatus.Pending } && existing.RequesterId == issuer.Id;
        var accept = code.Kind == FriendCodeKind.Qr || issuerAlreadyAskedMe;

        if (existing is null)
        {
            existing = new Friendship { RequesterId = me, AddresseeId = issuer.Id, CreatedAt = now };
            _db.Friendships.Add(existing);
        }
        else if (!issuerAlreadyAskedMe)
        {
            existing.RequesterId = me;
            existing.AddresseeId = issuer.Id;
            existing.CreatedAt = now;
        }
        existing.Status = accept ? FriendshipStatus.Accepted : FriendshipStatus.Pending;
        existing.RespondedAt = accept ? now : null;

        await _db.SaveChangesAsync(ct);
        await tx.CommitAsync(ct);

        var status = accept ? "Friends" : "Pending";
        var myUsername = await _db.Users.AsNoTracking()
            .Where(u => u.Id == me).Select(u => u.Username).FirstAsync(ct);
        await _hub.Clients.Group($"user-{issuer.Id}").SendAsync(
            "FriendCodeRedeemed",
            new FriendCodeRedeemedEvent(existing.Id, me, myUsername, code.Kind.ToString(), status), ct);

        return Ok(new RedeemFriendCodeResponse(status, issuer.Id, issuer.Username, existing.Id));
    }
}
