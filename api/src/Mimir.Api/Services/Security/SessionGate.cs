using System.Collections.Concurrent;
using System.Security.Claims;
using Microsoft.AspNetCore.SignalR;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.Services.Security;

/// <summary>
/// Kapatılan oturumun erişim belirtecini ve açık bağlantısını süresini beklemeden düşürür.
/// Bellekteki kayıt tek sunucu içindir; asıl kayıt veritabanındadır.
/// </summary>
public sealed class SessionGate
{
    public const string Claim = "session";
    private const int MaxOpen = 10_000;

    private readonly ConcurrentDictionary<Guid, string> _closed = new();
    private readonly ConcurrentDictionary<Guid, byte> _open = new();
    private readonly ConcurrentDictionary<string, (Guid User, Guid? Session, HubCallerContext Context)> _live = new();

    public static Guid? SessionOf(ClaimsPrincipal? user) =>
        Guid.TryParse(user?.FindFirstValue(Claim), out var id) ? id : null;

    /// <summary> Oturum açıksa `null`, kapandıysa nedeni. </summary>
    public async Task<string?> ClosedReasonAsync(MimirDbContext db, Guid session, CancellationToken ct)
    {
        if (_closed.TryGetValue(session, out var reason)) return reason;
        if (_open.ContainsKey(session)) return null;
        var row = await db.UserSessions.AsNoTracking().Where(s => s.Id == session)
            .Select(s => new { s.ClosedAt, s.CloseReason }).FirstOrDefaultAsync(ct);
        if (row is null) return UserSession.SignedOut;
        if (row.ClosedAt is not null) return row.CloseReason ?? UserSession.SignedOut;
        if (_open.Count >= MaxOpen) _open.Clear();
        // Bu sırada kapatıldıysa da `_closed` önce sorulduğu için geçerli sayılmaz.
        _open[session] = 0;
        return _closed.GetValueOrDefault(session);
    }

    public void Track(Guid user, HubCallerContext context) =>
        _live[context.ConnectionId] = (user, SessionOf(context.User), context);

    public void Untrack(string connectionId) => _live.TryRemove(connectionId, out _);

    /// <summary> Veritabanına yazıldıktan sonra çağrılır. </summary>
    public void Close(Guid user, IReadOnlyDictionary<Guid, string> sessions)
    {
        foreach (var (id, reason) in sessions)
        {
            _closed[id] = reason;
            _open.TryRemove(id, out _);
        }
        // Oturumu bilinmeyen eski bağlantı da kaldırılan cihazın olabilir; değilse yeniden bağlanır.
        foreach (var (_, live) in _live)
            if (live.User == user && (live.Session is not { } id || sessions.ContainsKey(id)))
                live.Context.Abort();
    }
}
