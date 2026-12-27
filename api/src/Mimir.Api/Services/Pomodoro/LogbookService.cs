using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.Services.Pomodoro;

/// <summary> Odanın kayıt defteri (docs/adr/034): oturumlar, kim ne kadar kaldı. Ders bilgisi hiçbir yanıtta yer almaz. </summary>
public class LogbookService(MimirDbContext db)
{
    // Defterden önceki kayıtlarda yalnızca odak süresi var; aradaki molalar oturumu bölmesin.
    private static readonly TimeSpan Gap = TimeSpan.FromMinutes(30);

    private record Stay(Guid User, DateTime From, DateTime To);

    /// <param name="month"> Türkiye saatiyle ayın ilk günü. </param>
    public async Task<PomodoroLogbookDto> ReadAsync(Guid id, DateOnly month, DateTime now, CancellationToken ct)
    {
        var start = LevelService.StartOf(month);
        var end = LevelService.StartOf(month.AddMonths(1));
        // Ay sınırını aşan oturum bölünmesin diye iki yandan pay bırakılır.
        var (first, last) = (start.AddDays(-2), end.AddDays(2));

        var stays = (await db.PomodoroVisits.AsNoTracking().Where(v => v.ConversationId == id && v.LeftAt >= first && v.JoinedAt < last).ToListAsync(ct))
            .ConvertAll(v => new Stay(v.UserId, v.JoinedAt, v.LeftAt));
        var seated = await db.PomodoroSeats.AsNoTracking().Where(s => s.ConversationId == id).ToListAsync(ct);
        stays.AddRange(seated.Where(s => s.JoinedAt < last).Select(s => new Stay(s.UserId, s.JoinedAt, PomodoroService.PresentUntil(s, now))));
        var focus = await db.PomodoroFocus.AsNoTracking().Where(f => f.ConversationId == id && f.EndedAt >= first && f.EndedAt < last)
            .Select(f => new { f.UserId, f.EndedAt, f.Seconds, f.Completed }).ToListAsync(ct);
        stays.AddRange(focus.Select(f => new Stay(f.UserId, f.EndedAt.AddSeconds(-f.Seconds), f.EndedAt)));
        var done = await db.PomodoroCards.AsNoTracking().Where(c => c.ConversationId == id && c.DoneAt >= first && c.DoneAt < last && c.AssigneeId != null)
            .OrderBy(c => c.DoneAt).Select(c => new { c.AssigneeId, c.DoneAt, c.Title }).ToListAsync(ct);

        var sessions = new List<List<Stay>>();
        var until = DateTime.MinValue;
        foreach (var stay in stays.OrderBy(s => s.From))
        {
            if (sessions.Count == 0 || stay.From > until + Gap) sessions.Add([]);
            sessions[^1].Add(stay);
            if (stay.To > until) until = stay.To;
        }

        var users = stays.Select(s => s.User).ToHashSet();
        var names = await db.Users.AsNoTracking().Where(u => users.Contains(u.Id)).ToDictionaryAsync(u => u.Id, u => u.Username, ct);
        var pages = sessions.Select(all =>
        {
            var from = all.Min(s => s.From);
            var to = all.Max(s => s.To);
            var people = all.GroupBy(s => s.User).Select(g =>
            {
                var own = focus.Where(f => f.UserId == g.Key && f.EndedAt > from && f.EndedAt <= to).ToList();
                return new PomodoroLogPersonDto(g.Key, names.GetValueOrDefault(g.Key) ?? "?", Length(g), own.Sum(f => f.Seconds), own.Count(f => f.Completed),
                    done.Where(c => c.AssigneeId == g.Key && c.DoneAt >= from && c.DoneAt <= to).Select(c => c.Title).ToList());
            }).OrderByDescending(p => p.StaySeconds).ThenBy(p => p.Username).ToList();
            return (From: from, Page: new PomodoroLogSessionDto(Ms(from), Ms(to), seated.Any(s => s.JoinedAt >= from && s.JoinedAt <= to && PomodoroService.PresentUntil(s, now) == now), people));
        }).Where(s => s.From >= start && s.From < end).Reverse().Select(s => s.Page).ToList();

        var earlier = await db.PomodoroVisits.AnyAsync(v => v.ConversationId == id && v.JoinedAt < start, ct) ||
            await db.PomodoroFocus.AnyAsync(f => f.ConversationId == id && f.EndedAt < start, ct);
        return new PomodoroLogbookDto(month.ToString("yyyy-MM", System.Globalization.CultureInfo.InvariantCulture), earlier, end <= now, pages);
    }

    // Oturuş ile odak kaydı aynı süreyi iki kez anlatır; üst üste binen kısım bir kez sayılır.
    private static int Length(IEnumerable<Stay> stays)
    {
        var total = TimeSpan.Zero;
        var until = DateTime.MinValue;
        foreach (var stay in stays.OrderBy(s => s.From))
        {
            var from = stay.From > until ? stay.From : until;
            if (stay.To <= from) continue;
            total += stay.To - from;
            until = stay.To;
        }
        return (int)total.TotalSeconds;
    }

    private static long Ms(DateTime utc) => new DateTimeOffset(DateTime.SpecifyKind(utc, DateTimeKind.Utc)).ToUnixTimeMilliseconds();
}
