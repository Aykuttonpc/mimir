using System.Security.Claims;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;
using Microsoft.AspNetCore.RateLimiting;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.Controllers;

/// <summary>
/// Uçtan uca şifreli profil fotoğrafları (ADR-032). Sunucu şifreli baytı ve her cihaza ayrı
/// mühürlenmiş anahtarı taşır; ikisini de yalnızca sahibi ve arkadaşları alabilir.
/// </summary>
[ApiController]
[Route("api/avatars")]
[Authorize]
public class AvatarsController(MimirDbContext db) : ControllerBase
{
    private Guid Me =>
        Guid.TryParse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub"), out var id)
            ? id : throw new InvalidOperationException("user_id_missing");

    private Guid? Device => Guid.TryParse(Request.Headers["X-Device-Id"].FirstOrDefault(), out var id) ? id : null;

    private IQueryable<Guid> Circle(Guid me) => db.Users
        .Where(u => u.Id == me || db.Friendships.Any(f => f.Status == FriendshipStatus.Accepted
            && ((f.RequesterId == me && f.AddresseeId == u.Id) || (f.AddresseeId == me && f.RequesterId == u.Id))))
        .Select(u => u.Id);

    private IQueryable<CryptoDevice> Reachable(Guid me) =>
        db.CryptoDevices.Where(d => d.Signature != null && Circle(me).Contains(d.UserId));

    // GET /api/avatars — kimin fotoğrafı var, hangi sürümü ve bu cihaza mühürlü anahtarı
    [HttpGet]
    public async Task<List<AvatarDto>> List(CancellationToken ct)
    {
        var (me, device) = (Me, Device);
        return await db.UserAvatars.AsNoTracking().Where(a => Circle(me).Contains(a.UserId))
            .Join(db.Users, a => a.UserId, u => u.Id, (a, u) => new AvatarDto(a.UserId, u.Username, a.Version,
                db.AvatarKeys.Where(k => k.OwnerId == a.UserId && k.DeviceId == device
                    && db.CryptoDevices.Any(d => d.Id == k.DeviceId && d.UserId == me)).Select(k => k.Content).FirstOrDefault()))
            .ToListAsync(ct);
    }

    // GET /api/avatars/{userId}
    [HttpGet("{userId:guid}")]
    public async Task<IActionResult> Get(Guid userId, CancellationToken ct)
    {
        var me = Me;
        var found = await db.UserAvatars.AsNoTracking()
            .FirstOrDefaultAsync(a => a.UserId == userId && Circle(me).Contains(a.UserId), ct);
        return found is null ? NotFound() : Ok(new AvatarDataDto(found.Version, found.Data));
    }

    // PUT /api/avatars/me
    [HttpPut("me")]
    [EnableRateLimiting("avatar")]
    [RequestSizeLimit(192 * 1024)]
    public async Task<IActionResult> Set([FromBody] SetAvatarRequest req, CancellationToken ct)
    {
        if (req.Version == Guid.Empty || req.Data.Length is 0 or > AvatarLimits.MaxData)
            return BadRequest(new { error = "invalid_image" });
        var me = Me;
        await using var tx = await db.Database.BeginTransactionAsync(ct);
        // İki cihaz aynı anda yüklerse sonuncusu kalır.
        await db.Database.ExecuteSqlAsync($"""
            INSERT INTO user_avatars ("UserId", "Version", "Data") VALUES ({me}, {req.Version}, {req.Data})
            ON CONFLICT ("UserId") DO UPDATE SET "Version" = excluded."Version", "Data" = excluded."Data"
            """, ct);
        await db.AvatarKeys.Where(k => k.OwnerId == me).ExecuteDeleteAsync(ct);
        await tx.CommitAsync(ct);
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

    // GET /api/avatars/me/missing — anahtarı henüz almamış cihazlar
    [HttpGet("me/missing")]
    public async Task<AvatarMissingDto> Missing(CancellationToken ct)
    {
        var (me, device) = (Me, Device);
        var version = await db.UserAvatars.Where(a => a.UserId == me).Select(a => (Guid?)a.Version).FirstOrDefaultAsync(ct);
        if (version is null) return new(null, []);
        var devices = await Reachable(me)
            .Where(d => d.Id != device && !db.AvatarKeys.Any(k => k.OwnerId == me && k.DeviceId == d.Id))
            .Select(d => new AvatarDeviceDto(d.UserId, d.Id, d.Curve25519Key)).ToListAsync(ct);
        return new(version, devices);
    }

    // PUT /api/avatars/me/keys
    [HttpPut("me/keys")]
    [RequestSizeLimit(3 * 1024 * 1024)]
    public async Task<IActionResult> Share([FromBody] ShareAvatarRequest req, CancellationToken ct)
    {
        if (req.Keys.Any(k => !MessageLimits.IsDirectEnvelope(k.Content))) return BadRequest(new { error = "invalid_key" });
        var me = Me;
        await using var tx = await db.Database.BeginTransactionAsync(ct);
        // Kilit, araya giren yeni fotoğrafın yanına eski anahtarın yazılmasını önler.
        var current = await db.UserAvatars.FromSql($"""SELECT * FROM user_avatars WHERE "UserId" = {me} FOR SHARE""")
            .AsNoTracking().Select(a => (Guid?)a.Version).ToListAsync(ct);
        if (current.FirstOrDefault() != req.Version) return Conflict(new { error = "avatar_changed" });
        var ids = req.Keys.Select(k => k.DeviceId).ToList();
        var allowed = await Reachable(me).Where(d => ids.Contains(d.Id)).Select(d => d.Id).ToListAsync(ct);
        foreach (var key in req.Keys.Where(k => allowed.Contains(k.DeviceId)))
            await db.Database.ExecuteSqlAsync($"""
                INSERT INTO avatar_keys ("OwnerId", "DeviceId", "Content")
                SELECT {me}, d."Id", {key.Content} FROM crypto_devices d WHERE d."Id" = {key.DeviceId}
                ON CONFLICT DO NOTHING
                """, ct);
        await tx.CommitAsync(ct);
        return NoContent();
    }

    // DELETE /api/avatars/{userId}/key — açılamayan anahtar bırakılır, sahibi yenisini gönderir
    [HttpDelete("{userId:guid}/key")]
    public async Task<IActionResult> Drop(Guid userId, CancellationToken ct)
    {
        var (me, device) = (Me, Device);
        await db.AvatarKeys.Where(k => k.OwnerId == userId && k.DeviceId == device
            && db.CryptoDevices.Any(d => d.Id == k.DeviceId && d.UserId == me)).ExecuteDeleteAsync(ct);
        return NoContent();
    }
}
