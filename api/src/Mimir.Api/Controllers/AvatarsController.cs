using System.Security.Claims;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;
using Microsoft.AspNetCore.RateLimiting;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Services.Profile;

namespace Mimir.Api.Controllers;

/// <summary> Profil fotoğrafları (ADR-032). Yalnızca arkadaşlar ve ortak sohbeti olanlar görür. </summary>
[ApiController]
[Route("api/avatars")]
[Authorize]
public class AvatarsController(MimirDbContext db) : ControllerBase
{
    private Guid Me =>
        Guid.TryParse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub"), out var id)
            ? id : throw new InvalidOperationException("user_id_missing");

    private IQueryable<UserAvatar> Visible(Guid me) => db.UserAvatars.AsNoTracking().Where(a =>
        a.UserId == me
        || db.Friendships.Any(f => f.Status == FriendshipStatus.Accepted
            && ((f.RequesterId == me && f.AddresseeId == a.UserId) || (f.AddresseeId == me && f.RequesterId == a.UserId)))
        || db.ConversationMembers.Any(mine => mine.UserId == me && mine.LeftAt == null
            && db.ConversationMembers.Any(theirs => theirs.ConversationId == mine.ConversationId
                && theirs.UserId == a.UserId && theirs.LeftAt == null)));

    // GET /api/avatars — kimin fotoğrafı var, hangi sürümü; resimlerin kendisi ayrı istenir
    [HttpGet]
    public async Task<List<AvatarDto>> List(CancellationToken ct) => await Visible(Me)
        .Join(db.Users, a => a.UserId, u => u.Id, (a, u) => new AvatarDto(a.UserId, u.Username, a.Version))
        .ToListAsync(ct);

    // GET /api/avatars/{userId}
    [HttpGet("{userId:guid}")]
    public async Task<IActionResult> Get(Guid userId, CancellationToken ct)
    {
        var found = await Visible(Me).FirstOrDefaultAsync(a => a.UserId == userId, ct);
        return found is null ? NotFound() : Ok(new AvatarImageDto(found.Version, found.Jpeg));
    }

    // PUT /api/avatars/me
    [HttpPut("me")]
    [EnableRateLimiting("avatar")]
    [RequestSizeLimit(192 * 1024)]
    public async Task<IActionResult> Set([FromBody] SetAvatarRequest req, CancellationToken ct)
    {
        if (AvatarImage.Clean(req.Jpeg) is not { } jpeg) return BadRequest(new { error = "invalid_image" });
        var (me, version) = (Me, Guid.NewGuid());
        // İki cihaz aynı anda yüklerse sonuncusu kalır.
        await db.Database.ExecuteSqlAsync($"""
            INSERT INTO user_avatars ("UserId", "Version", "Jpeg") VALUES ({me}, {version}, {jpeg})
            ON CONFLICT ("UserId") DO UPDATE SET "Version" = excluded."Version", "Jpeg" = excluded."Jpeg"
            """, ct);
        return NoContent();
    }

    // DELETE /api/avatars/me
    [HttpDelete("me")]
    public async Task<IActionResult> Remove(CancellationToken ct)
    {
        var me = Me;
        await db.UserAvatars.Where(a => a.UserId == me).ExecuteDeleteAsync(ct);
        return NoContent();
    }
}
