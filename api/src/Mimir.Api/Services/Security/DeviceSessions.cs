using Microsoft.EntityFrameworkCore;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.Services.Security;

/// <summary>
/// Cihaz ile oturumun bağı (ADR-024). Bağ, istemcinin söylediği numaradan değil, oturumun
/// kendi imzasıyla kaydettiği cihaz anahtarından kurulur.
/// </summary>
public sealed class DeviceSessions(MimirDbContext db, SessionGate gate)
{
    /// <summary> Aynı hesabın cihaz ekleme, onaylama ve kaldırma işleri sıraya girer. </summary>
    public Task LockAsync(Guid user, CancellationToken ct) =>
        db.Database.ExecuteSqlAsync($"""SELECT 1 FROM users WHERE "Id" = {user} FOR NO KEY UPDATE""", ct);

    public Task<bool> IsRemovedAsync(Guid user, string curve, string ed, CancellationToken ct) =>
        db.RemovedDevices.AnyAsync(r => r.UserId == user && (r.Curve25519Key == curve || r.Ed25519Key == ed), ct);

    public Task<bool> IsClosedAsync(Guid? session, CancellationToken ct) =>
        db.UserSessions.AnyAsync(s => s.Id == session && s.ClosedAt != null, ct);

    public Task BindAsync(Guid user, Guid? session, string curve, CancellationToken ct) =>
        db.UserSessions.Where(s => s.Id == session && s.UserId == user && s.DeviceKey != curve)
            .ExecuteUpdateAsync(s => s.SetProperty(x => x.DeviceKey, curve), ct);

    /// <summary>
    /// Cihazı siler, anahtarını kalıcı olarak reddedilenlere yazar ve oturumlarını kapatır.
    /// Dönen oturumlar, işlem tamamlanınca <see cref="SessionGate.Close"/>'a verilir.
    /// </summary>
    public async Task<Dictionary<Guid, string>> RemoveAsync(CryptoDevice device, Guid? current, CancellationToken ct)
    {
        if (!await IsRemovedAsync(device.UserId, device.Curve25519Key, device.Ed25519Key, ct))
        {
            db.RemovedDevices.Add(new RemovedDevice
            {
                UserId = device.UserId, Curve25519Key = device.Curve25519Key, Ed25519Key = device.Ed25519Key,
            });
            await db.SaveChangesAsync(ct);
        }
        await db.CryptoDevices.Where(d => d.Id == device.Id).ExecuteDeleteAsync(ct);
        var bound = await db.UserSessions
            .Where(s => s.UserId == device.UserId && s.DeviceKey == device.Curve25519Key && s.ClosedAt == null)
            .Select(s => s.Id).ToListAsync(ct);
        // Kendi cihazını silen istemci çıkış yapıyordur; ona "kaldırıldın" denmez.
        var reasons = bound.ToDictionary(id => id, id => id == current ? UserSession.SignedOut : UserSession.DeviceRemoved);
        await CloseAsync(reasons, ct);
        return reasons;
    }

    public async Task CloseAsync(IReadOnlyDictionary<Guid, string> sessions, CancellationToken ct)
    {
        var now = DateTime.UtcNow;
        foreach (var (id, reason) in sessions)
        {
            await db.UserSessions.Where(s => s.Id == id && s.ClosedAt == null).ExecuteUpdateAsync(s => s
                .SetProperty(x => x.ClosedAt, now).SetProperty(x => x.CloseReason, reason), ct);
            await db.RefreshTokens.Where(r => r.SessionId == id && r.RevokedAt == null).ExecuteUpdateAsync(s => s
                .SetProperty(x => x.RevokedAt, now).SetProperty(x => x.RevokedReason, reason), ct);
            // Kaldırılan telefona "yeni mesaj" ve arama uyandırması da gitmesin.
            await db.UserDeviceTokens.Where(t => t.SessionId == id).ExecuteDeleteAsync(ct);
        }
    }

    /// <summary> Hesabın bütün oturumlarını kapatır; dönenler kayıttan sonra <see cref="Drop"/>'a verilir. </summary>
    public async Task<Dictionary<Guid, string>> CloseAllAsync(Guid user, string revokedReason, CancellationToken ct)
    {
        var now = DateTime.UtcNow;
        var open = await db.UserSessions.Where(s => s.UserId == user && s.ClosedAt == null).Select(s => s.Id).ToListAsync(ct);
        await db.UserSessions.Where(s => open.Contains(s.Id)).ExecuteUpdateAsync(s => s
            .SetProperty(x => x.ClosedAt, now).SetProperty(x => x.CloseReason, UserSession.SignedOut), ct);
        await db.RefreshTokens.Where(r => r.UserId == user && r.RevokedAt == null).ExecuteUpdateAsync(s => s
            .SetProperty(x => x.RevokedAt, now).SetProperty(x => x.RevokedReason, revokedReason), ct);
        await db.UserDeviceTokens.Where(t => t.UserId == user).ExecuteDeleteAsync(ct);
        return open.ToDictionary(id => id, _ => UserSession.SignedOut);
    }

    public void Drop(Guid user, IReadOnlyDictionary<Guid, string> sessions) => gate.Close(user, sessions);
}
