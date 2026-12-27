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
/// Uçtan uca şifreleme anahtar dizini (ADR-024). Sunucu yalnızca açık anahtar dağıtır.
/// </summary>
[ApiController]
[Route("api/keys")]
[Authorize]
public class KeysController : ControllerBase
{
    private const int MaxDevicesPerUser = 10;
    private const int MaxOneTimeKeysPerDevice = 200;

    private readonly MimirDbContext _db;
    private readonly DeviceSessions _sessions;
    private readonly IHubContext<DmHub> _hub;

    public KeysController(MimirDbContext db, DeviceSessions sessions, IHubContext<DmHub> hub)
    {
        _db = db;
        _sessions = sessions;
        _hub = hub;
    }

    // Hesabın açık istemcileri yeni cihaz uyarısını sıradaki mesajı beklemeden göstersin.
    private Task AnnounceAsync(Guid me) => _hub.Clients.Group($"user-{me}").SendAsync("DevicesChanged");

    private Guid CurrentUserId =>
        Guid.TryParse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub"), out var id)
            ? id : throw new InvalidOperationException("user_id_missing");

    // POST /api/keys/devices — bu cihazın kimlik anahtarlarını kaydet (tekrarı zararsız)
    [HttpPost("devices")]
    [EnableRateLimiting("keys-write")]
    public async Task<IActionResult> RegisterDevice([FromBody] RegisterCryptoDeviceRequest req, CancellationToken ct)
    {
        var me = CurrentUserId;
        var curve = req.Curve25519.TrimEnd('=');
        var ed = req.Ed25519.TrimEnd('=');

        if (!Ed25519Verifier.TryDecode(curve, 32, out _))
            return BadRequest(new { error = "invalid_key" });
        // Sahiplik kanıtı: başkasının açık anahtarı kendi cihazı gibi kaydedilemez.
        if (!Ed25519Verifier.Verify(ed, $"mimir-device:{me}:{curve}", req.Signature))
            return BadRequest(new { error = "invalid_signature" });

        var label = (req.Label ?? "").Trim();
        var now = DateTime.UtcNow;

        await using var tx = await _db.Database.BeginTransactionAsync(ct);
        await _sessions.LockAsync(me, ct);
        var session = SessionGate.SessionOf(User);
        if (await _sessions.IsRemovedAsync(me, curve, ed, ct))
        {
            var closed = new Dictionary<Guid, string>();
            if (session is { } id) closed[id] = UserSession.DeviceRemoved;
            await _sessions.CloseAsync(closed, ct);
            await tx.CommitAsync(ct);
            _sessions.Drop(me, closed);
            return StatusCode(StatusCodes.Status410Gone, new { error = UserSession.DeviceRemoved });
        }

        // Kilidi beklerken kaldırılan cihaz, eldeki belirteciyle yeni bir anahtar da kaydedemez.
        if (await _sessions.IsClosedAsync(session, ct)) return Unauthorized(new { error = UserSession.SignedOut });

        var existing = await _db.CryptoDevices.FirstOrDefaultAsync(d => d.Curve25519Key == curve, ct);
        if (existing is not null)
        {
            if (existing.UserId != me || existing.Ed25519Key != ed)
                return Conflict(new { error = "key_in_use" });
            existing.Label = label;
            existing.Signature = req.Signature;
            existing.LastSeenAt = now;
            await _db.SaveChangesAsync(ct);
            await _sessions.BindAsync(me, session, curve, ct);
            await tx.CommitAsync(ct);
            return Ok(await ToOwnDto(existing, ct));
        }

        if (await _db.CryptoDevices.CountAsync(d => d.UserId == me, ct) >= MaxDevicesPerUser)
            return BadRequest(new { error = "too_many_devices" });

        var device = new CryptoDevice
        {
            UserId = me, Curve25519Key = curve, Ed25519Key = ed, Label = label,
            Signature = req.Signature, CreatedAt = now, LastSeenAt = now,
        };
        _db.CryptoDevices.Add(device);
        await _db.SaveChangesAsync(ct);
        await _sessions.BindAsync(me, session, curve, ct);
        await tx.CommitAsync(ct);
        await AnnounceAsync(me);
        return Ok(await ToOwnDto(device, ct));
    }

    // GET /api/keys/devices — kendi cihazlarım ve kalan anahtar sayıları
    [HttpGet("devices")]
    public async Task<IActionResult> MyDevices(CancellationToken ct)
    {
        var me = CurrentUserId;
        var devices = await _db.CryptoDevices.AsNoTracking()
            .Where(d => d.UserId == me)
            .OrderBy(d => d.CreatedAt)
            .Select(d => new OwnCryptoDeviceDto(
                d.Id, d.Curve25519Key, d.Ed25519Key, d.Label, d.CreatedAt,
                _db.OneTimeKeys.Count(k => k.DeviceId == d.Id), d.FallbackKey != null))
            .ToListAsync(ct);
        return Ok(devices);
    }

    // DELETE /api/keys/devices/{deviceId} — cihazı kaldır; aynı anahtarla geri dönemez, oturumu kapanır
    [HttpDelete("devices/{deviceId:guid}")]
    public async Task<IActionResult> RemoveDevice(Guid deviceId, CancellationToken ct)
    {
        var me = CurrentUserId;
        await using var tx = await _db.Database.BeginTransactionAsync(ct);
        await _sessions.LockAsync(me, ct);
        var device = await _db.CryptoDevices.AsNoTracking()
            .FirstOrDefaultAsync(d => d.Id == deviceId && d.UserId == me, ct);
        if (device is null) return NotFound();
        var closed = await _sessions.RemoveAsync(device, SessionGate.SessionOf(User), ct);
        await tx.CommitAsync(ct);
        _sessions.Drop(me, closed);
        await AnnounceAsync(me);
        return NoContent();
    }

    // POST /api/keys/devices/{deviceId}/approval — yeni cihazımı eski bir cihazım onayladı
    [HttpPost("devices/{deviceId:guid}/approval")]
    [EnableRateLimiting("keys-write")]
    public async Task<IActionResult> ApproveDevice(
        Guid deviceId, [FromBody] ApproveDeviceRequest req, CancellationToken ct)
    {
        var me = CurrentUserId;
        var approver = req.Ed25519.TrimEnd('=');
        await using var tx = await _db.Database.BeginTransactionAsync(ct);
        await _sessions.LockAsync(me, ct);
        var device = await _db.CryptoDevices.FirstOrDefaultAsync(d => d.Id == deviceId && d.UserId == me, ct);
        if (device is null) return NotFound();

        var by = await _db.CryptoDevices.AsNoTracking()
            .FirstOrDefaultAsync(d => d.UserId == me && d.Ed25519Key == approver, ct);
        if (by is null || by.Id == device.Id)
            return BadRequest(new { error = "unknown_approver" });
        if (!Ed25519Verifier.Verify(approver,
                $"mimir-approve:{me}:{device.Curve25519Key}:{device.Ed25519Key}", req.Signature))
            return BadRequest(new { error = "invalid_signature" });

        // İki cihaz birbirini onaylar; eskisine duyulan güveni taşıyan imzayı yenisininki ezmesin.
        var established = by.CreatedAt >= device.CreatedAt && device.ApprovedByEd25519 is { } previous &&
            await _db.CryptoDevices.AnyAsync(d => d.UserId == me && d.Ed25519Key == previous, ct);
        if (!established)
        {
            device.ApprovedByEd25519 = approver;
            device.ApprovalSignature = req.Signature;
            await _db.SaveChangesAsync(ct);
        }
        await tx.CommitAsync(ct);
        await AnnounceAsync(me);
        return NoContent();
    }

    // POST /api/keys/devices/{deviceId}/one-time-keys — imzalı tek kullanımlık anahtar yükle
    [HttpPost("devices/{deviceId:guid}/one-time-keys")]
    [EnableRateLimiting("keys-write")]
    public async Task<IActionResult> UploadOneTimeKeys(
        Guid deviceId, [FromBody] UploadOneTimeKeysRequest req, CancellationToken ct)
    {
        var me = CurrentUserId;
        var device = await _db.CryptoDevices.FirstOrDefaultAsync(d => d.Id == deviceId && d.UserId == me, ct);
        if (device is null) return NotFound();

        foreach (var k in req.Keys)
        {
            if (!Ed25519Verifier.TryDecode(k.Key, 32, out _))
                return BadRequest(new { error = "invalid_key" });
            if (!Ed25519Verifier.Verify(device.Ed25519Key, k.Key, k.Signature))
                return BadRequest(new { error = "invalid_signature" });
        }

        var existingIds = await _db.OneTimeKeys
            .Where(k => k.DeviceId == deviceId)
            .Select(k => k.KeyId)
            .ToListAsync(ct);
        var known = existingIds.ToHashSet();

        // Yarıda kalmış yükleme yeniden denenebilir: bilinen anahtarlar atlanır.
        var fresh = req.Keys.Where(k => known.Add(k.KeyId)).ToList();
        if (existingIds.Count + fresh.Count > MaxOneTimeKeysPerDevice)
            return BadRequest(new { error = "too_many_keys" });

        var now = DateTime.UtcNow;
        _db.OneTimeKeys.AddRange(fresh.Select(k => new OneTimeKey
        {
            DeviceId = deviceId, KeyId = k.KeyId, Key = k.Key, Signature = k.Signature, CreatedAt = now,
        }));
        device.LastSeenAt = now;
        await _db.SaveChangesAsync(ct);

        return Ok(new OneTimeKeyCountResponse(existingIds.Count + fresh.Count));
    }

    // PUT /api/keys/devices/{deviceId}/fallback-key — imzalı yedek anahtarı yükle ya da yenile
    [HttpPut("devices/{deviceId:guid}/fallback-key")]
    [EnableRateLimiting("keys-write")]
    public async Task<IActionResult> SetFallbackKey(
        Guid deviceId, [FromBody] OneTimeKeyDto req, CancellationToken ct)
    {
        var me = CurrentUserId;
        var device = await _db.CryptoDevices.FirstOrDefaultAsync(d => d.Id == deviceId && d.UserId == me, ct);
        if (device is null) return NotFound();

        if (!Ed25519Verifier.TryDecode(req.Key, 32, out _))
            return BadRequest(new { error = "invalid_key" });
        if (!Ed25519Verifier.Verify(device.Ed25519Key, req.Key, req.Signature))
            return BadRequest(new { error = "invalid_signature" });

        device.FallbackKeyId = req.KeyId;
        device.FallbackKey = req.Key;
        device.FallbackKeySignature = req.Signature;
        device.LastSeenAt = DateTime.UtcNow;
        await _db.SaveChangesAsync(ct);
        return NoContent();
    }

    // GET /api/keys/users/{userId}/devices — karşı tarafın cihazları (parmak izi doğrulaması için)
    [HttpGet("users/{userId:guid}/devices")]
    public async Task<IActionResult> UserDevices(Guid userId, CancellationToken ct)
    {
        if (!await CanSeeKeysOf(userId, ct)) return NotFound();

        var devices = await _db.CryptoDevices.AsNoTracking()
            .Where(d => d.UserId == userId && d.Signature != null)
            .OrderBy(d => d.CreatedAt)
            .Select(d => new CryptoDeviceDto(d.Id, d.UserId, d.Curve25519Key, d.Ed25519Key, d.Label, d.CreatedAt,
                d.Signature!,
                d.ApprovedByEd25519 == null ? null : new ApprovedByDto(d.ApprovedByEd25519, d.ApprovalSignature!)))
            .ToListAsync(ct);
        return Ok(devices);
    }

    // POST /api/keys/users/{userId}/claim — oturum kurmak için her cihazdan bir anahtar al
    [HttpPost("users/{userId:guid}/claim")]
    [EnableRateLimiting("keys-claim")]
    public async Task<IActionResult> Claim(Guid userId, [FromQuery] Guid? deviceId, CancellationToken ct)
    {
        if (!await CanSeeKeysOf(userId, ct)) return NotFound();

        var devices = await _db.CryptoDevices.AsNoTracking()
            .Where(d => d.UserId == userId && (deviceId == null || d.Id == deviceId))
            .OrderBy(d => d.CreatedAt)
            .ToListAsync(ct);

        var result = new List<ClaimedDeviceKeyDto>(devices.Count);
        foreach (var d in devices)
        {
            var key = await TakeOneTimeKey(d.Id, ct);
            if (key is not null)
            {
                result.Add(new ClaimedDeviceKeyDto(d.Id, d.Curve25519Key, d.Ed25519Key,
                    new OneTimeKeyDto(key.KeyId, key.Key, key.Signature), false));
                continue;
            }
            // Havuz boşsa yedek anahtar verilir: cihaz çevrimdışıyken de oturum açılabilsin.
            var fallback = d.FallbackKey is null ? null
                : new OneTimeKeyDto(d.FallbackKeyId!, d.FallbackKey, d.FallbackKeySignature!);
            result.Add(new ClaimedDeviceKeyDto(d.Id, d.Curve25519Key, d.Ed25519Key, fallback, fallback is not null));
        }
        return Ok(result);
    }

    // Koşullu silme: aynı anahtar eşzamanlı iki isteğe verilemez.
    private async Task<OneTimeKey?> TakeOneTimeKey(Guid deviceId, CancellationToken ct)
    {
        for (var attempt = 0; attempt < 5; attempt++)
        {
            var key = await _db.OneTimeKeys.AsNoTracking()
                .Where(k => k.DeviceId == deviceId)
                .OrderBy(k => k.CreatedAt).ThenBy(k => k.Id)
                .FirstOrDefaultAsync(ct);
            if (key is null) return null;

            var taken = await _db.OneTimeKeys.Where(k => k.Id == key.Id).ExecuteDeleteAsync(ct);
            if (taken == 1) return key;
        }
        return null;
    }

    // Anahtarlar yalnızca kendime, arkadaşlarıma ve ortak sohbet üyelerine açık.
    private async Task<bool> CanSeeKeysOf(Guid userId, CancellationToken ct)
    {
        var me = CurrentUserId;
        if (userId == me) return true;

        var friends = await _db.Friendships.AnyAsync(f =>
            f.Status == FriendshipStatus.Accepted &&
            ((f.RequesterId == me && f.AddresseeId == userId) ||
             (f.RequesterId == userId && f.AddresseeId == me)), ct);
        if (friends) return true;

        return await _db.ConversationMembers.AnyAsync(m =>
            m.UserId == me && m.LeftAt == null &&
            _db.ConversationMembers.Any(o =>
                o.ConversationId == m.ConversationId && o.UserId == userId && o.LeftAt == null), ct);
    }

    private async Task<OwnCryptoDeviceDto> ToOwnDto(CryptoDevice d, CancellationToken ct) =>
        new(d.Id, d.Curve25519Key, d.Ed25519Key, d.Label, d.CreatedAt,
            await _db.OneTimeKeys.CountAsync(k => k.DeviceId == d.Id, ct), d.FallbackKey != null);
}
