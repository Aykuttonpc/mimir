using Microsoft.AspNetCore.SignalR;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Hubs;
using Mimir.Api.Services.Calls;
using Mimir.Api.Services.Conversations;

namespace Mimir.Api.Services.Pomodoro;

/// <summary> Pomodoro odası: ortak sayaç, oturanlar, plan ve haftalık yarış. </summary>
public class PomodoroService(
    MimirDbContext db,
    IConversationService convs,
    IHubContext<DmHub> hub,
    RoomPulse pulse,
    GroupCallService calls,
    LevelService levels,
    LessonService lessons,
    BoardService board)
{
    // Kapanmayı unutan yarışı şişirmesin; telefonu masada duran da oyundan düşmesin.
    private static readonly TimeSpan SeatLease = TimeSpan.FromHours(2);
    private static readonly TimeSpan PlanGrace = TimeSpan.FromHours(1);
    // Türkiye yaz saati uygulamaz; kapsayıcıda saat dilimi verisi olmayabilir.
    private static readonly TimeSpan LocalOffset = TimeSpan.FromHours(3);
    // Tek sunucu örneği var: zamanlayıcı ile düğmeler aynı turu iki kez bitiremesin.
    private static readonly SemaphoreSlim Gate = new(1, 1);

    private static long Ms(DateTime utc) => new DateTimeOffset(DateTime.SpecifyKind(utc, DateTimeKind.Utc)).ToUnixTimeMilliseconds();
    private static DateTime LocalDay(DateTime utc) => DateTime.SpecifyKind((utc + LocalOffset).Date, DateTimeKind.Utc);

    // ───── Okuma ─────

    public async Task<PomodoroStateDto?> StateAsync(Guid id, Guid me, CancellationToken ct = default)
    {
        var room = await db.PomodoroRooms.AsNoTracking().FirstOrDefaultAsync(r => r.ConversationId == id, ct);
        if (room is null) return null;

        var members = await (
            from m in db.ConversationMembers.AsNoTracking()
            join u in db.Users.AsNoTracking() on m.UserId equals u.Id
            where m.ConversationId == id && m.LeftAt == null
            orderby u.Username
            select new { m.UserId, u.Username, m.Role, m.CanRunTimer }).ToListAsync(ct);
        var mine = members.FirstOrDefault(m => m.UserId == me);
        if (mine is null) return null;

        var seats = await db.PomodoroSeats.AsNoTracking().Where(s => s.ConversationId == id)
            .OrderBy(s => s.JoinedAt).ToListAsync(ct);
        var votes = await db.PomodoroPlanVotes.AsNoTracking().Where(v => v.ConversationId == id)
            .Select(v => v.UserId).ToListAsync(ct);

        var now = DateTime.UtcNow;
        var today = LocalDay(now);
        var monday = today.AddDays(-(((int)today.DayOfWeek + 6) % 7));
        var since = today.AddDays(-90) - LocalOffset;
        var days = await db.PomodoroFocus.AsNoTracking()
            .Where(f => f.ConversationId == id && f.EndedAt >= since)
            .GroupBy(f => new { f.UserId, Day = f.EndedAt.AddHours(3).Date })
            .Select(g => new { g.Key.UserId, g.Key.Day, Seconds = g.Sum(f => f.Seconds), Rounds = g.Count(f => f.Completed) })
            .ToListAsync(ct);

        // Süren turun dakikaları da sayılır; yarış tur bitmeden hareket etsin.
        int Live(Guid user) => seats.FirstOrDefault(s => s.UserId == user) is { } s ? Uncounted(room, s, now) : 0;
        int Today(Guid user) => days.Where(d => d.UserId == user && d.Day.Date == today.Date).Sum(d => d.Seconds) + Live(user);

        var inCall = calls.Participants(id).Select(p => p.UserId).ToHashSet();
        var name = members.ToDictionary(m => m.UserId, m => m.Username);
        var race = members.Select(m =>
        {
            var own = days.Where(d => d.UserId == m.UserId).ToList();
            var week = own.Where(d => d.Day.Date >= monday.Date).ToList();
            var live = Live(m.UserId);
            var worked = own.Where(d => d.Seconds > 0).Select(d => d.Day.Date).ToHashSet();
            if (live > 0) worked.Add(today.Date);
            // Bugün henüz çalışmamış olan serisini gün bitene kadar korur.
            var day = worked.Contains(today.Date) ? today.Date : today.Date.AddDays(-1);
            var streak = 0;
            for (; worked.Contains(day); day = day.AddDays(-1)) streak++;
            return new PomodoroRaceDto(m.UserId, m.Username, week.Sum(d => d.Seconds) + live, week.Sum(d => d.Rounds),
                streak, seats.Any(s => s.UserId == m.UserId));
        }).OrderByDescending(r => r.Seconds).ThenBy(r => r.Username).ToList();

        var champion = days.Where(d => d.Day.Date < monday.Date && d.Day.Date >= monday.Date.AddDays(-7) && name.ContainsKey(d.UserId))
            .GroupBy(d => d.UserId).Select(g => new PomodoroChampionDto(name[g.Key], g.Sum(d => d.Seconds)))
            .OrderByDescending(c => c.Seconds).FirstOrDefault();

        var admin = mine.Role != ConversationMemberRole.Member;
        return new PomodoroStateDto(
            id, room.Phase.ToString(), room.Round, room.RoundsPerSet, room.StopAfterRound,
            SecondsLeft(room, now), Length(room, room.Phase) * 60, room.PausedSecondsLeft is not null,
            room.FocusMinutes, room.ShortBreakMinutes, room.LongBreakMinutes,
            admin || mine.CanRunTimer, admin, seats.Any(s => s.UserId == me),
            seats.Where(s => name.ContainsKey(s.UserId))
                .Select(s => new PomodoroSeatDto(s.UserId, name[s.UserId], s.Goal, s.GoalDone, inCall.Contains(s.UserId), Today(s.UserId))).ToList(),
            race, race.Sum(r => r.Seconds), room.WeeklyGoalMinutes, champion,
            room.PlanAt is { } at
                ? new PomodoroPlanDto(Ms(at), room.PlanRounds, votes.Where(name.ContainsKey).Select(v => name[v]).ToList(), votes.Contains(me))
                : null,
            pulse.Feed(id),
            members.Select(m => new PomodoroMemberDto(m.UserId, m.Username, m.Role != ConversationMemberRole.Member, m.CanRunTimer)).ToList(),
            await levels.ReadAsync(room, me, members.ConvertAll(m => m.UserId), await LiveAsync(me, now, ct), now, ct),
            await lessons.ReadAsync(me, seats.FirstOrDefault(s => s.UserId == me), await LiveLessonsAsync(me, now, ct), now, ct),
            room is { Phase: PomodoroPhase.Focus, PausedSecondsLeft: null } && seats.Any(s => s.UserId == me && s is { Goal: null, NoGoal: false }),
            seats.FirstOrDefault(s => s.UserId == me)?.CardId,
            await board.DueAsync(id, me, now, ct));
    }

    /// <summary> Grubun mesaj bildirimi şu an kimlere ertelenmeli? </summary>
    public async Task<HashSet<Guid>> FocusingAsync(Guid id, CancellationToken ct = default) =>
        (await (from s in db.PomodoroSeats.AsNoTracking()
                join r in db.PomodoroRooms.AsNoTracking() on s.ConversationId equals r.ConversationId
                where r.ConversationId == id && r.Phase == PomodoroPhase.Focus && r.PausedSecondsLeft == null
                select s.UserId).ToListAsync(ct)).ToHashSet();

    // ───── Oturma ─────

    public Task JoinAsync(Guid id, Guid me, CancellationToken ct) => ChangeAsync(id, async (room, now) =>
    {
        if (await db.PomodoroSeats.FindAsync([id, me], ct) is { } seat)
        {
            Resume(seat, now);
            return;
        }
        db.PomodoroSeats.Add(new PomodoroSeat { ConversationId = id, UserId = me, JoinedAt = now, LastSeenAt = now, CountedFrom = now });
        pulse.Say(id, $"{await NameAsync(me, ct)} odaya girdi");
        if (room.Phase == PomodoroPhase.Idle && room.PlanAt <= now) await StartPlannedAsync(room, now);
    }, ct);

    public Task LeaveAsync(Guid id, Guid user, CancellationToken ct = default) => ChangeAsync(id, async (room, now) =>
    {
        db.PomodoroPlanVotes.RemoveRange(db.PomodoroPlanVotes.Where(v => v.ConversationId == id && v.UserId == user &&
            !db.ConversationMembers.Any(m => m.ConversationId == id && m.UserId == user && m.LeftAt == null)));
        if (await db.PomodoroSeats.FindAsync([id, user], ct) is not { } seat) return;
        Count(room, seat, now, completed: false);
        Write(seat, PresentUntil(seat, now));
        db.PomodoroSeats.Remove(seat);
        pulse.Say(id, $"{await NameAsync(user, ct)} odadan ayrıldı");
        After(() => pulse.ReleaseAsync(id, [user]));
        if (!await db.PomodoroSeats.AnyAsync(s => s.ConversationId == id && s.UserId != user, ct)) Stop(room, now);
    }, ct);

    /// <summary> Yalnızca kullanıcının kendi hareketi çağırır; push ile uyanan telefon sayılmaz. </summary>
    public async Task SeenAsync(Guid id, Guid me, CancellationToken ct = default)
    {
        var now = DateTime.UtcNow;
        var fresh = await db.PomodoroSeats.Where(s => s.ConversationId == id && s.UserId == me && s.LastSeenAt >= now - SeatLease)
            .ExecuteUpdateAsync(s => s.SetProperty(x => x.LastSeenAt, now), ct);
        if (fresh > 0) return;
        await ChangeAsync(id, async (_, at) =>
        {
            if (await db.PomodoroSeats.FindAsync([id, me], ct) is { } seat) Resume(seat, at);
            return false;
        }, ct);
    }

    /// <summary> Uzun süre ses çıkarmayan oturan, defterde son görüldüğü ana kadar kalmış sayılır. </summary>
    public static DateTime PresentUntil(PomodoroSeat seat, DateTime now) => seat.LastSeenAt < now - SeatLease ? seat.LastSeenAt : now;

    // Günler sonra aynı koltuğa dönen, aradaki sürede odada görünmesin.
    private void Resume(PomodoroSeat seat, DateTime now)
    {
        if (seat.LastSeenAt < now - SeatLease)
        {
            Write(seat, seat.LastSeenAt);
            seat.JoinedAt = now;
        }
        seat.LastSeenAt = now;
    }

    private void Write(PomodoroSeat seat, DateTime until)
    {
        // Girip hemen çıkmak defteri doldurmasın.
        if (until - seat.JoinedAt < TimeSpan.FromMinutes(1)) return;
        db.PomodoroVisits.Add(new PomodoroVisit { ConversationId = seat.ConversationId, UserId = seat.UserId, JoinedAt = seat.JoinedAt, LeftAt = until });
    }

    /// <summary> Listeden seçilen hedef dersini de getirir; elle yazılan hedef seçili dersi değiştirmez. </summary>
    public Task<string?> GoalAsync(Guid id, Guid me, PomodoroGoalRequest req, CancellationToken ct) => EditAsync(id, me, async (room, now) =>
    {
        if (req.CardId is not null || (req.AddCard && !string.IsNullOrWhiteSpace(req.Goal))) return await CardGoalAsync(room, me, req, now, ct);
        PomodoroTask? task = null;
        if (req.TaskId is { } chosen && (task = await lessons.TaskAsync(me, chosen, ct)) is not { DoneAt: null }) return LessonService.Gone;
        if (await db.PomodoroSeats.FindAsync([id, me], ct) is not { } seat) return null;
        var text = task?.Text ?? (string.IsNullOrWhiteSpace(req.Goal) ? null : req.Goal.Trim());
        // Aynı metni yeniden gönderen eski istemci listeyle bağı koparmasın.
        if (task is not null || text != seat.Goal)
        {
            seat.TaskId = task?.Id;
            Hold(room, seat, null, now);
        }
        seat.NoGoal = req.None;
        if (task is not null) Assign(room, seat, task.LessonId, now);
        seat.Goal = text;
        seat.GoalDone = null;
        seat.LastSeenAt = now;
        return null;
    }, ct);

    // Seçilen ya da yazılan kart "Yapılıyor"a geçer ve seçenin üstüne yazılır.
    private async Task<string?> CardGoalAsync(PomodoroRoom room, Guid me, PomodoroGoalRequest req, DateTime now, CancellationToken ct)
    {
        if (await db.PomodoroSeats.FindAsync([room.ConversationId, me], ct) is not { } seat) return null;
        PomodoroCard? card;
        if (req.CardId is { } chosen)
        {
            if (await board.CardAsync(room.ConversationId, chosen, ct) is not { State: not CardState.Done } found) return BoardService.Gone;
            if (found.AssigneeId is { } owner && owner != me && await convs.GetActiveMemberAsync(room.ConversationId, owner, ct) is not null) return "card_taken";
            card = found;
            card.AssigneeId = me;
            await board.MoveAsync(card, me, CardState.Doing, now, ct);
        }
        else
        {
            (var error, card) = await board.AddAsync(room.ConversationId, me, new PomodoroCardRequest(req.Goal!, State: nameof(CardState.Doing), AssigneeId: me), now, ct);
            if (error is not null) return error;
        }
        Hold(room, seat, card!.Id, now);
        (seat.Goal, seat.GoalDone, seat.TaskId, seat.NoGoal, seat.LastSeenAt) = (card.Title, null, null, false, now);
        return null;
    }

    // Seçimden önceki süre eski karta yazılır.
    private void Hold(PomodoroRoom room, PomodoroSeat seat, Guid? card, DateTime now)
    {
        if (seat.CardId == card) return;
        Count(room, seat, now, completed: false);
        seat.CardId = card;
    }

    /// <summary> Panoyu değiştirir; hata kodu döner. Değişen pano herkese duyurulur. </summary>
    public async Task<string?> BoardAsync(Guid id, Func<BoardService, DateTime, Task<string?>> change, CancellationToken ct)
    {
        string? error = null;
        await ChangeAsync(id, async (room, now) =>
        {
            // Süren odak karta yazılmadan kart biterse çalışılmamış sayılırdı.
            await foreach (var seat in Seats(id).WithCancellation(ct)) if (seat.CardId is not null) Count(room, seat, now, completed: false);
            error = await change(board, now);
            return error is null;
        }, ct);
        return error;
    }

    public Task<string?> PickLessonAsync(Guid id, Guid me, Guid? lesson, CancellationToken ct) => EditAsync(id, me, async (room, now) =>
    {
        if (lesson is { } chosen && await lessons.LessonAsync(me, chosen, ct) is null) return LessonService.Gone;
        if (await db.PomodoroSeats.FindAsync([id, me], ct) is not { } seat) return null;
        // Başka dersin hedefi seçili kalırsa süre yanlış yere yazılıyor gibi görünür.
        if (lesson is not null && lesson != seat.LessonId && seat.TaskId is not null) (seat.Goal, seat.GoalDone, seat.TaskId) = (null, null, null);
        Assign(room, seat, lesson, now);
        seat.LastSeenAt = now;
        return null;
    }, ct);

    // Seçimden önceki süre eski derse yazılır.
    private void Assign(PomodoroRoom room, PomodoroSeat seat, Guid? lesson, DateTime now)
    {
        if (seat.LessonId == lesson) return;
        Count(room, seat, now, completed: false);
        seat.LessonId = lesson;
    }

    public Task<string?> GoalResultAsync(Guid id, Guid me, bool done, CancellationToken ct) => EditAsync(id, me, async (room, now) =>
    {
        if (await db.PomodoroSeats.FindAsync([id, me], ct) is not { Goal: not null } seat) return null;
        var news = done && seat.GoalDone != true;
        if (seat.TaskId is { } task) await lessons.TickAsync(me, task, done, now, ct);
        if (seat.CardId is { } chosen && await board.CardAsync(id, chosen, ct) is { } card)
        {
            Count(room, seat, now, completed: false);
            await board.MoveAsync(card, me, done ? CardState.Done : CardState.Doing, now, ct);
        }
        if (news) pulse.Say(id, $"{await NameAsync(me, ct)} hedefini bitirdi ✅");
        seat.GoalDone = done;
        seat.LastSeenAt = now;
        return null;
    }, ct);

    /// <summary>
    /// Kişinin listesini değiştirir; hata kodu döner. Gruba yalnızca herkesin gördüğü hedef değiştiyse haber gider,
    /// kişinin öteki cihazları ise hangi odayı açık tutuyorsa orada yenilenir.
    /// </summary>
    public Task<string?> ListAsync(Guid id, Guid me, Func<LessonService, DateTime, Task<string?>> change, CancellationToken ct) =>
        EditAsync(id, me, (_, now) => change(lessons, now), ct);

    private async Task<string?> EditAsync(Guid id, Guid me, Func<PomodoroRoom, DateTime, Task<string?>> change, CancellationToken ct)
    {
        string? error = null;
        List<Guid> shown = [];
        await ChangeAsync(id, async (room, now) =>
        {
            error = await change(room, now);
            shown = db.ChangeTracker.Entries<PomodoroSeat>()
                .Where(s => s.Property(x => x.Goal).IsModified || s.Property(x => x.GoalDone).IsModified)
                .Select(s => s.Entity.ConversationId).ToList();
            // Ders değişirken yazılan süre seviye atlatabilir; onu grup da görür.
            if (_counted.Count > 0) shown = shown.Append(id).Distinct().ToList();
            return false;
        }, ct);
        if (error is not null) return error;
        foreach (var room in shown) await AnnounceAsync(room, ct);
        var mine = await db.PomodoroRooms.AsNoTracking()
            .Where(r => db.ConversationMembers.Any(m => m.ConversationId == r.ConversationId && m.UserId == me && m.LeftAt == null))
            .Select(r => r.ConversationId).ToListAsync(ct);
        foreach (var room in mine.Except(shown)) await hub.Clients.Group($"user-{me}").SendAsync("PomodoroChanged", new PomodoroChangedEvent(room), ct);
        return null;
    }

    public Task DailyGoalAsync(Guid id, Guid me, int minutes, CancellationToken ct) => ChangeAsync(id, async (_, now) =>
        await levels.GoalAsync(me, minutes, await LiveAsync(me, now, ct), now, ct), ct);

    /// <summary> Puana çevrilmemiş eski odak kayıtlarını işler; açılışta bir kez çağrılır. </summary>
    public async Task CatchUpAsync(CancellationToken ct)
    {
        foreach (var user in await levels.PendingAsync(ct))
        {
            await Gate.WaitAsync(ct);
            try
            {
                db.ChangeTracker.Clear();
                await levels.SettleAsync([user], null, DateTime.UtcNow, ct);
            }
            finally
            {
                Gate.Release();
            }
        }
    }

    // ───── Sayaç ─────

    public Task StartAsync(Guid id, CancellationToken ct) => ChangeAsync(id, async (room, now) =>
    {
        if (room.PausedSecondsLeft is { } left)
        {
            room.PausedSecondsLeft = null;
            room.PhaseStartedAt = now;
            room.PhaseEndsAt = now.AddSeconds(left);
            await foreach (var seat in Seats(id).WithCancellation(ct)) seat.CountedFrom = now;
        }
        else if (room.Phase == PomodoroPhase.Idle)
        {
            room.StopAfterRound = 0;
            await AskAgainAsync(id);
            Begin(room, PomodoroPhase.Focus, 1, now);
        }
    }, ct);

    public Task PauseAsync(Guid id, CancellationToken ct) => ChangeAsync(id, async (room, now) =>
    {
        if (room.PhaseEndsAt is null) return;
        await foreach (var seat in Seats(id)) Count(room, seat, now, completed: false);
        room.PausedSecondsLeft = Math.Max(1, SecondsLeft(room, now));
        room.PhaseEndsAt = null;
    }, ct);

    public Task SkipAsync(Guid id, CancellationToken ct) => ChangeAsync(id, async (room, now) =>
    {
        if (room.Phase != PomodoroPhase.Idle) await NextAsync(room, now, natural: false);
    }, ct);

    public Task StopAsync(Guid id, CancellationToken ct) => ChangeAsync(id, async (room, now) =>
    {
        var users = new List<Guid>();
        await foreach (var seat in Seats(id))
        {
            Count(room, seat, now, completed: false);
            users.Add(seat.UserId);
        }
        Stop(room, now);
        After(() => pulse.ReleaseAsync(id, users));
    }, ct);

    public Task SettingsAsync(Guid id, PomodoroSettingsRequest req, CancellationToken ct) => ChangeAsync(id, async (room, now) =>
    {
        var live = 0;
        await foreach (var seat in Seats(id)) live += Uncounted(room, seat, now);
        await levels.WeekGoalAsync(room, req.WeeklyGoalMinutes, live, now, ct);
        // İstenmedikçe süren evre bozulmaz; yeni süreler bir sonrakinde başlar.
        room.FocusMinutes = req.FocusMinutes;
        room.ShortBreakMinutes = req.ShortBreakMinutes;
        room.LongBreakMinutes = req.LongBreakMinutes;
        room.RoundsPerSet = req.RoundsPerSet;
        room.WeeklyGoalMinutes = req.WeeklyGoalMinutes;
        if (!req.RestartPhase || room.Phase == PomodoroPhase.Idle) return;
        // O ana kadar çalışılan süre kaybolmasın diye önce yazılır.
        await foreach (var seat in Seats(id)) Count(room, seat, now, completed: false);
        var paused = room.PausedSecondsLeft is not null;
        Begin(room, room.Phase, room.Round, now);
        if (!paused) return;
        room.PausedSecondsLeft = Length(room, room.Phase) * 60;
        room.PhaseEndsAt = null;
    }, ct);

    // ───── Plan ─────

    public Task PlanAsync(Guid id, Guid me, PomodoroPlanRequest? plan, CancellationToken ct)
    {
        return ChangeAsync(id, async (room, _) =>
        {
            db.PomodoroPlanVotes.RemoveRange(db.PomodoroPlanVotes.Where(v => v.ConversationId == id));
            await db.SaveChangesAsync(ct);
            room.PlanAt = plan is null ? null : DateTimeOffset.FromUnixTimeMilliseconds(plan.AtMs).UtcDateTime;
            room.PlanRounds = plan?.Rounds ?? 0;
            if (plan is null) return;
            db.PomodoroPlanVotes.Add(new PomodoroPlanVote { ConversationId = id, UserId = me });
            var others = (await convs.GetMemberIdsAsync(id, ct)).Where(u => u != me).ToList();
            var (title, name, clock) = (await TitleAsync(id, ct), await NameAsync(me, ct), Clock(room.PlanAt!.Value));
            After(() => pulse.NotifyAsync(others, id, "plan", title, $"{name} {clock} için {plan.Rounds} tur planladı. Katılıyor musun?"));
        }, ct);
    }

    public Task VoteAsync(Guid id, Guid me, bool joining, CancellationToken ct) => ChangeAsync(id, async (room, _) =>
    {
        var vote = await db.PomodoroPlanVotes.FindAsync([id, me], ct);
        if (room.PlanAt is null || joining == vote is not null) return;
        if (joining) db.PomodoroPlanVotes.Add(new PomodoroPlanVote { ConversationId = id, UserId = me });
        else db.PomodoroPlanVotes.Remove(vote!);
    }, ct);

    // ───── Zamanı gelenler ─────

    public async Task<List<Guid>> DueAsync(CancellationToken ct)
    {
        var now = DateTime.UtcNow;
        return await db.PomodoroRooms.AsNoTracking()
            .Where(r => r.PhaseEndsAt <= now || r.PlanAt <= now)
            .Select(r => r.ConversationId).ToListAsync(ct);
    }

    /// <summary> Zamanlayıcı her saniye çağırır; yapılacak iş yoksa kimseye haber gitmez. </summary>
    public Task TickAsync(Guid id, CancellationToken ct) => ChangeAsync(id, async (room, now) =>
    {
        var changed = false;
        if (room.PhaseEndsAt <= now)
        {
            await NextAsync(room, now, natural: true);
            changed = true;
        }
        if (room.PlanAt <= now)
        {
            var occupied = await db.PomodoroSeats.AnyAsync(s => s.ConversationId == id, ct);
            if (!_announced.TryGetValue(id, out var at) || at != room.PlanAt)
            {
                _announced[id] = room.PlanAt!.Value;
                var joining = await db.PomodoroPlanVotes.Where(v => v.ConversationId == id).Select(v => v.UserId).ToListAsync(ct);
                var (title, rounds) = (await TitleAsync(id, ct), room.PlanRounds);
                After(() => pulse.NotifyAsync(joining, id, "plan", title, $"Planlanan {rounds} tur başlıyor. Oda açık, gel."));
                changed = true;
            }
            if (room.Phase != PomodoroPhase.Idle || room.PlanAt < now - PlanGrace)
            {
                ClearPlan(room);
                changed = true;
            }
            else if (occupied)
            {
                await StartPlannedAsync(room, now);
                changed = true;
            }
        }
        return changed;
    }, ct);

    private static readonly System.Collections.Concurrent.ConcurrentDictionary<Guid, DateTime> _announced = new();

    // ───── İç işler ─────

    private Task ChangeAsync(Guid id, Func<PomodoroRoom, DateTime, Task> change, CancellationToken ct) =>
        ChangeAsync(id, async (room, now) => { await change(room, now); return true; }, ct);

    private async Task ChangeAsync(Guid id, Func<PomodoroRoom, DateTime, Task<bool>> change, CancellationToken ct)
    {
        await Gate.WaitAsync(ct);
        bool changed;
        try
        {
            // Oda, sıra beklerken başka bir istekle değişmiş olabilir.
            db.ChangeTracker.Clear();
            _counted.Clear();
            _worked.Clear();
            _after.Clear();
            var now = DateTime.UtcNow;
            var room = await db.PomodoroRooms.FirstOrDefaultAsync(r => r.ConversationId == id, ct);
            if (room is null) return;
            changed = await change(room, now);
            foreach (var (worked, seconds) in _worked)
                if (await db.PomodoroCards.FindAsync([worked], ct) is { } card && db.Entry(card).State != EntityState.Deleted) card.FocusSeconds += seconds;
            var cards = db.ChangeTracker.Entries<PomodoroCard>().Where(c => c.State != EntityState.Deleted).Select(c => c.Entity).ToList();
            // Biten turu gören, puanını da görmeli.
            await using var tx = await db.Database.BeginTransactionAsync(ct);
            await db.SaveChangesAsync(ct);
            if (_counted.Count > 0) await levels.SettleAsync(_counted, room, now, ct);
            if (cards.Count > 0) await levels.CardsAsync(cards, now, ct);
            await tx.CommitAsync(ct);
        }
        finally
        {
            Gate.Release();
        }
        if (changed) await AnnounceAsync(id, ct);
        foreach (var send in _after.ToList()) await send();
    }

    // Bildirim dış sunucuya gider; beklerken bütün odaların kilidini tutmasın.
    private void After(Func<Task> send) => _after.Add(send);

    public async Task AnnounceAsync(Guid id, CancellationToken ct = default) =>
        await hub.Clients.Groups(await convs.GetLiveGroupsAsync(id, ct)).SendAsync("PomodoroChanged", new PomodoroChangedEvent(id), ct);

    private IAsyncEnumerable<PomodoroSeat> Seats(Guid id) =>
        db.PomodoroSeats.Where(s => s.ConversationId == id).AsAsyncEnumerable();

    private Task<string> NameAsync(Guid user, CancellationToken ct) =>
        db.Users.Where(u => u.Id == user).Select(u => u.Username).FirstAsync(ct);

    private async Task<string> TitleAsync(Guid id, CancellationToken ct) =>
        await db.Conversations.Where(c => c.Id == id).Select(c => c.Name).FirstOrDefaultAsync(ct) ?? "Pomodoro";

    private static string Clock(DateTime utc) => (utc + LocalOffset).ToString("dd.MM HH:mm", System.Globalization.CultureInfo.InvariantCulture);

    private static int Length(PomodoroRoom room, PomodoroPhase phase) => phase switch
    {
        PomodoroPhase.ShortBreak => room.ShortBreakMinutes,
        PomodoroPhase.LongBreak => room.LongBreakMinutes,
        _ => room.FocusMinutes,
    };

    private static int SecondsLeft(PomodoroRoom room, DateTime now) =>
        room.PausedSecondsLeft ?? (room.PhaseEndsAt is { } end ? Math.Max(0, (int)Math.Ceiling((end - now).TotalSeconds)) : 0);

    private static int Uncounted(PomodoroRoom room, PomodoroSeat seat, DateTime now)
    {
        if (room.Phase != PomodoroPhase.Focus || room.PhaseEndsAt is not { } end) return 0;
        var from = seat.CountedFrom > room.PhaseStartedAt ? seat.CountedFrom : room.PhaseStartedAt;
        return Math.Max(0, (int)((end < now ? end : now) - from).TotalSeconds);
    }

    /// <summary> Süren turun bugüne düşen ve puana çevrilmemiş saniyesi; iki odada oturan için uzun olanı. </summary>
    private async Task<Func<PomodoroLevel, int>> LiveAsync(Guid user, DateTime now, CancellationToken ct)
    {
        var seated = await FocusedAsync(user, ct);
        var midnight = LevelService.StartOf(LevelService.Today(now));
        return level =>
        {
            var since = level.CountedUntil > midnight ? level.CountedUntil : midnight;
            return seated.Select(x =>
            {
                var end = x.Room.PhaseEndsAt < now ? x.Room.PhaseEndsAt.Value : now;
                return Math.Min(Uncounted(x.Room, x.Seat, now), Math.Max(0, (int)(end - since).TotalSeconds));
            }).DefaultIfEmpty().Max();
        };
    }

    private async Task<List<(PomodoroSeat Seat, PomodoroRoom Room)>> FocusedAsync(Guid user, CancellationToken ct) =>
        (await (from s in db.PomodoroSeats.AsNoTracking()
                join r in db.PomodoroRooms.AsNoTracking() on s.ConversationId equals r.ConversationId
                where s.UserId == user && r.Phase == PomodoroPhase.Focus && r.PhaseEndsAt != null
                select new { Seat = s, Room = r }).ToListAsync(ct)).ConvertAll(x => (x.Seat, x.Room));

    /// <summary> Süren odağın derse düşen saniyesi: bu haftaki ve bütün parçası. </summary>
    private async Task<Dictionary<Guid, (int Week, int Total)>> LiveLessonsAsync(Guid user, DateTime now, CancellationToken ct)
    {
        var seated = (await FocusedAsync(user, ct)).Where(x => x.Seat.LessonId is not null).ToList();
        if (seated.Count == 0) return [];
        var counted = await db.PomodoroLevels.Where(l => l.UserId == user).Select(l => l.CountedUntil).FirstOrDefaultAsync(ct);
        var monday = LevelService.StartOf(LevelService.Monday(LevelService.Today(now)));
        return seated.GroupBy(x => x.Seat.LessonId!.Value).ToDictionary(g => g.Key, g => g.Select(x =>
        {
            var end = x.Room.PhaseEndsAt < now ? x.Room.PhaseEndsAt.Value : now;
            var total = Math.Min(Uncounted(x.Room, x.Seat, now), Math.Max(0, (int)(end - counted).TotalSeconds));
            return (Week: Math.Min(total, Math.Max(0, (int)(end - monday).TotalSeconds)), Total: total);
        }).MaxBy(x => x.Total));
    }

    private readonly List<Guid> _counted = [];
    private readonly Dictionary<Guid, int> _worked = [];
    private readonly List<Func<Task>> _after = [];

    private void Count(PomodoroRoom room, PomodoroSeat seat, DateTime now, bool completed)
    {
        var seconds = Uncounted(room, seat, now);
        seat.CountedFrom = now;
        if (seconds == 0) return;
        _counted.Add(seat.UserId);
        if (seat.CardId is { } card) _worked[card] = _worked.GetValueOrDefault(card) + seconds;
        db.PomodoroFocus.Add(new PomodoroFocus
        {
            // Sunucu kapalıyken biten tur, açıldığı güne değil bittiği güne yazılır.
            ConversationId = room.ConversationId, UserId = seat.UserId, EndedAt = room.PhaseEndsAt < now ? room.PhaseEndsAt.Value : now, Seconds = seconds, Completed = completed,
            LessonId = seat.LessonId,
        });
    }

    private static void Begin(PomodoroRoom room, PomodoroPhase phase, int round, DateTime now)
    {
        room.Phase = phase;
        room.Round = round;
        room.PhaseStartedAt = now;
        room.PhaseEndsAt = now.AddMinutes(Length(room, phase));
        room.PausedSecondsLeft = null;
    }

    private static void Stop(PomodoroRoom room, DateTime now)
    {
        room.Phase = PomodoroPhase.Idle;
        room.Round = 0;
        room.PhaseStartedAt = now;
        room.PhaseEndsAt = null;
        room.PausedSecondsLeft = null;
        room.StopAfterRound = 0;
    }

    // Önceki oturumdan kalan bitmiş hedef yeni oturuma taşınmaz; başlamadan yazılan hedef durur.
    private async Task AskAgainAsync(Guid id)
    {
        await foreach (var seat in Seats(id))
        {
            seat.NoGoal = false;
            if (seat.GoalDone is not null) Forget(seat);
        }
    }

    private static void Forget(PomodoroSeat seat) =>
        (seat.Goal, seat.GoalDone, seat.TaskId, seat.CardId, seat.NoGoal) = (null, null, null, null, false);

    private async Task StartPlannedAsync(PomodoroRoom room, DateTime now)
    {
        await AskAgainAsync(room.ConversationId);
        Begin(room, PomodoroPhase.Focus, 1, now);
        room.StopAfterRound = room.PlanRounds;
        ClearPlan(room);
        pulse.Say(room.ConversationId, "Planlanan oturum başladı");
    }

    private void ClearPlan(PomodoroRoom room)
    {
        room.PlanAt = null;
        room.PlanRounds = 0;
        db.PomodoroPlanVotes.RemoveRange(db.PomodoroPlanVotes.Where(v => v.ConversationId == room.ConversationId));
    }

    private async Task NextAsync(PomodoroRoom room, DateTime now, bool natural)
    {
        var id = room.ConversationId;
        var seats = await db.PomodoroSeats.Where(s => s.ConversationId == id).ToListAsync();
        var title = await TitleAsync(id, default);

        if (room.Phase == PomodoroPhase.Focus)
        {
            // Tur içinde ders değiştirenin süresi birkaç kayda bölünmüştür.
            var parts = await db.PomodoroFocus.AsNoTracking().Where(f => f.ConversationId == id && f.EndedAt > room.PhaseStartedAt).ToListAsync();
            foreach (var seat in seats)
            {
                var stayed = Uncounted(room, seat, now) + parts.Where(f => f.UserId == seat.UserId && f.EndedAt > seat.JoinedAt).Sum(f => f.Seconds);
                Count(room, seat, now, natural && stayed >= Length(room, PomodoroPhase.Focus) * 30);
            }
            var users = seats.ConvertAll(s => s.UserId);
            if (natural) pulse.Say(id, $"{room.Round}. tur bitti, {seats.Count} kişi çalıştı");
            if (room.StopAfterRound > 0 && room.Round >= room.StopAfterRound)
            {
                Stop(room, now);
                After(() => pulse.NotifyAsync(users, id, "done", title, "Planlanan turların hepsi bitti. Eline sağlık!"));
            }
            else
            {
                var phase = room.Round % room.RoundsPerSet == 0 ? PomodoroPhase.LongBreak : PomodoroPhase.ShortBreak;
                Begin(room, phase, room.Round, now);
                var kind = phase == PomodoroPhase.LongBreak ? "Uzun mola" : "Mola";
                var text = $"{kind}: {Length(room, phase)} dakika. Hedefin bitti mi?";
                After(() => pulse.NotifyAsync(users, id, "break", title, text));
            }
            After(() => pulse.ReleaseAsync(id, users));
            return;
        }

        var stale = seats.Where(s => s.LastSeenAt < now - SeatLease).ToList();
        if (stale.Count > 0)
        {
            foreach (var seat in stale) Write(seat, seat.LastSeenAt);
            db.PomodoroSeats.RemoveRange(stale);
            var gone = stale.ConvertAll(s => s.UserId);
            After(() => pulse.NotifyAsync(gone, id, "left", title, "Uzun süredir ses çıkmadı, odadan kaldırıldın. Çalışıyorsan yeniden gir."));
        }
        var present = seats.Except(stale).ToList();
        if (present.Count == 0)
        {
            Stop(room, now);
            return;
        }
        // Ders sonraki turlarda da seçili kalır; onu gruptakiler görmez.
        present.ForEach(Forget);
        Begin(room, PomodoroPhase.Focus, room.Round + 1, now);
        var (here, started) = (present.ConvertAll(s => s.UserId), $"{room.Round}. tur başladı: {room.FocusMinutes} dakika odak.");
        After(() => pulse.NotifyAsync(here, id, "focus", title, started));
    }
}
