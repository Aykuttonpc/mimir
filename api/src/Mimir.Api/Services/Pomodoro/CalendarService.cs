using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.Services.Pomodoro;

/// <summary>
/// Grubun oturum takvimi (docs/adr/037). Yazan çağrılar <see cref="PomodoroService"/> kilidinin içinden gelir;
/// olmazsa hata kodu dönerler ve hiçbir şeyi değiştirmezler.
/// </summary>
public class CalendarService(MimirDbContext db)
{
    public const string Gone = "session_gone";
    public const int MaxUpcoming = 100;
    private const int DaysAhead = 180;
    private const int DaysShown = 60;

    public async Task<PomodoroCalendarDto> ReadAsync(Guid id, Guid me, DateTime now, CancellationToken ct)
    {
        var since = now.AddDays(-DaysShown);
        var sessions = await db.PomodoroSessions.AsNoTracking().Where(s => s.ConversationId == id && s.StartsAt >= since).OrderBy(s => s.StartsAt).ToListAsync(ct);
        var votes = (await (from v in db.PomodoroSessionVotes.AsNoTracking()
                            join s in db.PomodoroSessions on v.SessionId equals s.Id
                            join m in db.ConversationMembers on new { s.ConversationId, v.UserId } equals new { m.ConversationId, m.UserId }
                            join u in db.Users on v.UserId equals u.Id
                            where s.ConversationId == id && s.StartsAt >= since && m.LeftAt == null
                            orderby u.Username
                            select new { v.SessionId, v.UserId, u.Username }).ToListAsync(ct)).ToLookup(v => v.SessionId);
        return new PomodoroCalendarDto(sessions.ConvertAll(s => new PomodoroSessionDto(s.Id, new DateTimeOffset(s.StartsAt, TimeSpan.Zero).ToUnixTimeMilliseconds(),
            new DateTimeOffset(s.EndsAt, TimeSpan.Zero).ToUnixTimeMilliseconds(), votes[s.Id].Select(v => v.Username).ToList(), votes[s.Id].Any(v => v.UserId == me))));
    }

    public Task<PomodoroSession?> FindAsync(Guid id, Guid session, CancellationToken ct) =>
        db.PomodoroSessions.FirstOrDefaultAsync(s => s.Id == session && s.ConversationId == id, ct);

    public async Task<string?> AddAsync(Guid id, Guid me, DateTime at, DateTime until, DateTime now, CancellationToken ct)
    {
        if (at < now.AddMinutes(-1) || at > now.AddDays(DaysAhead) || until <= at || until > at.AddHours(24)) return "invalid_time";
        if (await db.PomodoroSessions.CountAsync(s => s.ConversationId == id && s.StartsAt >= now, ct) >= MaxUpcoming) return "too_many_sessions";
        var session = new PomodoroSession { ConversationId = id, StartsAt = at, EndsAt = until };
        db.PomodoroSessions.Add(session);
        db.PomodoroSessionVotes.Add(new PomodoroSessionVote { SessionId = session.Id, UserId = me });
        return null;
    }

    public Task<string?> Delete(PomodoroSession session)
    {
        db.PomodoroSessions.Remove(session);
        return Task.FromResult<string?>(null);
    }

    public async Task<string?> VoteAsync(PomodoroSession session, Guid me, bool joining, DateTime now, CancellationToken ct)
    {
        if (session.EndsAt < now) return "session_over";
        var vote = await db.PomodoroSessionVotes.FindAsync([session.Id, me], ct);
        if (joining && vote is null) db.PomodoroSessionVotes.Add(new PomodoroSessionVote { SessionId = session.Id, UserId = me });
        if (!joining && vote is not null) db.PomodoroSessionVotes.Remove(vote);
        return null;
    }

    public Task<List<PomodoroSession>> DueAsync(Guid id, DateTime now, CancellationToken ct) =>
        db.PomodoroSessions.Where(s => s.ConversationId == id && !s.Reminded && s.StartsAt <= now).ToListAsync(ct);

    /// <summary> Geleceğini söyleyip henüz odaya girmeyenler. </summary>
    public Task<List<Guid>> AbsentAsync(PomodoroSession session, CancellationToken ct) =>
        db.PomodoroSessionVotes.Where(v => v.SessionId == session.Id && !db.PomodoroSeats.Any(s => s.ConversationId == session.ConversationId && s.UserId == v.UserId))
            .Select(v => v.UserId).ToListAsync(ct);
}
