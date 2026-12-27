using System.Security.Claims;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;
using Microsoft.AspNetCore.RateLimiting;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Services.Security;

namespace Mimir.Api.Controllers;

/// <summary>
/// Kullanıcının kendi profili — me endpoint'leri (ADR-016).
/// </summary>
[ApiController]
[Route("api/me")]
[Authorize]
public class MeController : ControllerBase
{
    private readonly MimirDbContext _db;
    private readonly TokenGenerator _tokens;
    public MeController(MimirDbContext db, TokenGenerator tokens) { _db = db; _tokens = tokens; }

    private Guid CurrentUserId =>
        Guid.TryParse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub"), out var id)
            ? id : throw new InvalidOperationException("user_id_missing");

    // GET /api/me — kendi profilim
    [HttpGet]
    public async Task<IActionResult> Get(CancellationToken ct)
    {
        var u = await _db.Users.FirstOrDefaultAsync(x => x.Id == CurrentUserId, ct);
        if (u is null) return Unauthorized();
        return Ok(new MeDto(
            u.Id, u.Username, u.Email,
            u.Status.ToString(), u.IsAdmin, u.FriendKey, u.CreatedAt,
            u.ShareLastSeen, u.ShareReadReceipts));
    }

    // PATCH /api/me/privacy — son görülme ve okundu bilgisini paylaşma tercihi
    [HttpPatch("privacy")]
    public async Task<IActionResult> UpdatePrivacy([FromBody] UpdatePrivacyRequest req, CancellationToken ct)
    {
        var u = await _db.Users.FirstOrDefaultAsync(x => x.Id == CurrentUserId, ct);
        if (u is null) return Unauthorized();

        if (req.ShareLastSeen is { } lastSeen)
        {
            u.ShareLastSeen = lastSeen;
            // Kapatınca eski kayıt da silinir; yalnızca yeni yazımı durdurmak yetmez.
            if (!lastSeen) u.LastSeenAt = null;
        }
        if (req.ShareReadReceipts is { } receipts) u.ShareReadReceipts = receipts;
        u.UpdatedAt = DateTime.UtcNow;
        await _db.SaveChangesAsync(ct);
        return NoContent();
    }

    // POST /api/me/regenerate-friend-key
    [HttpPost("regenerate-friend-key")]
    public async Task<IActionResult> RegenerateFriendKey(CancellationToken ct)
    {
        var u = await _db.Users.FirstOrDefaultAsync(x => x.Id == CurrentUserId, ct);
        if (u is null) return Unauthorized();

        // Collision-free retry (12 char URL-safe ~10^21 entropy, retry rare)
        for (int i = 0; i < 5; i++)
        {
            var candidate = _tokens.GenerateUrlSafeToken(byteSize: 9); // ~12 char
            var taken = await _db.Users.AnyAsync(x => x.FriendKey == candidate, ct);
            if (!taken) { u.FriendKey = candidate; break; }
        }
        u.UpdatedAt = DateTime.UtcNow;
        await _db.SaveChangesAsync(ct);
        return Ok(new FriendKeyDto(u.FriendKey!));
    }

    // POST /api/me/delete — hesabı kalıcı siler; açık kalmış bir oturum tek başına yetmesin diye şifre ister
    [HttpPost("delete")]
    [EnableRateLimiting("auth-change-password")]
    public async Task<IActionResult> Delete([FromBody] DeleteAccountRequest req, [FromServices] AccountDeletion deletion) =>
        // İstemci bağlantıyı kesse de yarıda kalmaz.
        await deletion.DeleteAsync(CurrentUserId, req.Password, CancellationToken.None) is { } error
            ? BadRequest(new { error })
            : NoContent();
}
