using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.Services.Pomodoro;

/// <summary> Odak defterini puana, seriye ve bonusa çevirir. Yazan çağrılar <see cref="PomodoroService"/> kilidinin içinden gelir. </summary>
public class LevelService(MimirDbContext db, RoomPulse pulse, LessonService lessons)
{
    private static readonly TimeSpan LocalOffset = TimeSpan.FromHours(3);

    public static DateOnly Today(DateTime utc) => DateOnly.FromDateTime(utc + LocalOffset);
    public static DateTime StartOf(DateOnly day) => DateTime.SpecifyKind(day.ToDateTime(TimeOnly.MinValue), DateTimeKind.Utc) - LocalOffset;
    public static DateOnly Monday(DateOnly day) => day.AddDays(-(((int)day.DayOfWeek + 6) % 7));

    // ───── Okuma ─────

    /// <param name="live"> Süren turun bugüne düşen, henüz deftere yazılmamış saniyesi. </param>
    public async Task<PomodoroLevelsDto> ReadAsync(PomodoroRoom room, Guid me, List<Guid> members, Func<PomodoroLevel, int> live, DateTime now, CancellationToken ct)
    {
        var today = Today(now);
        var monday = Monday(today);
        var levels = await db.PomodoroLevels.AsNoTracking().Where(l => members.Contains(l.UserId)).ToDictionaryAsync(l => l.UserId, ct);
        var day = await db.PomodoroDays.AsNoTracking().FirstOrDefaultAsync(d => d.UserId == me && d.Day == today, ct);
        var week = await db.PomodoroWeeks.AsNoTracking().FirstOrDefaultAsync(w => w.ConversationId == room.ConversationId && w.Monday == monday, ct);

        var mine = levels.GetValueOrDefault(me) ?? new PomodoroLevel { UserId = me };
        var level = LevelRules.LevelOf(mine.Points);
        var goal = day?.GoalMinutes ?? GoalOn(mine, today);
        return new PomodoroLevelsDto(
            new PomodoroMyLevelDto(level, mine.Points, LevelRules.Ladder[level - 1].Points,
                level < LevelRules.Ladder.Count ? LevelRules.Ladder[level].Points : null,
                Math.Min(LevelRules.DayCap, (day?.Seconds ?? 0) + live(mine)), goal, LevelRules.GoalBonus(goal), day?.GoalMet ?? false,
                mine.GoalFrom > today ? mine.GoalMinutes : null,
                StreakOn(mine, today), mine.BestStreak, LevelRules.Badges(mine)),
            members.Select(m => levels.GetValueOrDefault(m) is { } l
                ? new PomodoroMemberLevelDto(m, LevelRules.LevelOf(l.Points), StreakOn(l, today))
                : new PomodoroMemberLevelDto(m, 1, 0)).ToList(),
            week?.GoalMinutes ?? room.WeeklyGoalMinutes, week?.Met ?? false, LevelRules.WeekBonus, LevelRules.Ladder);
    }

    // Bugün henüz çalışmamış olan serisini gün bitene kadar korur.
    private static int StreakOn(PomodoroLevel l, DateOnly today) => l.StreakEnd >= today.AddDays(-1) ? l.Streak : 0;

    private static int GoalOn(PomodoroLevel l, DateOnly day) => day >= l.GoalFrom ? l.GoalMinutes : l.PreviousGoalMinutes;

    // ───── Yazma ─────

    /// <summary> Puana çevrilmemiş odak kaydı olanlar: ilk kurulumda herkes, sonrasında yarım kalan işler. </summary>
    public Task<List<Guid>> PendingAsync(CancellationToken ct) =>
        db.PomodoroFocus.AsNoTracking().GroupBy(f => f.UserId).Select(g => new { g.Key, Last = g.Max(f => f.Id) })
            .Where(g => !db.PomodoroLevels.Any(l => l.UserId == g.Key && l.CountedId >= g.Last))
            .Select(g => g.Key).ToListAsync(ct);

    /// <summary> Yeni odak kayıtlarını puana çevirir. Oda verilmezse (geçmiş kayıtlar) akışa bir şey yazılmaz. </summary>
    public async Task SettleAsync(IEnumerable<Guid> users, PomodoroRoom? room, DateTime now, CancellationToken ct)
    {
        foreach (var user in users.Distinct().ToList())
        {
            var level = await LevelAsync(user, ct);
            var before = LevelRules.LevelOf(level.Points);
            var days = await db.PomodoroDays.Where(d => d.UserId == user).ToDictionaryAsync(d => d.Day, ct);
            var rows = await db.PomodoroFocus.AsNoTracking().Where(f => f.UserId == user && f.Id > level.CountedId).OrderBy(f => f.EndedAt).ToListAsync(ct);
            var byLesson = new Dictionary<(Guid, DateOnly), int>();
            foreach (var row in rows)
            {
                Credit(level, days, byLesson, row);
                level.CountedId = Math.Max(level.CountedId, row.Id);
            }
            await lessons.CreditAsync(byLesson, ct);
            var met = days.GetValueOrDefault(Today(now)) is { GoalMet: false } today && Meets(today);
            foreach (var day in days.Values.Where(d => !d.GoalMet && Meets(d)))
            {
                day.GoalMet = true;
                day.Bonus += LevelRules.GoalBonus(day.GoalMinutes);
            }
            Total(level, days.Values);
            if (room is null) continue;
            if (met) pulse.Say(room.ConversationId, $"{await NameAsync(user, ct)} günlük hedefini tamamladı");
            await CheerAsync(level, before, room.ConversationId, ct);
        }
        await db.SaveChangesAsync(ct);
        if (room is not null) await WeekAsync(room, now, ct);
    }

    /// <summary> Biten kartın puanı. Günlük sınır dolduysa kart puansız kapanır, ertesi güne sarkmaz. </summary>
    public async Task CardsAsync(List<PomodoroCard> cards, DateTime now, CancellationToken ct)
    {
        foreach (var card in cards.Where(c => c is { State: CardState.Done, Rewarded: false, AssigneeId: not null, FocusSeconds: >= LevelRules.CardSeconds }))
        {
            card.Rewarded = true;
            var level = await LevelAsync(card.AssigneeId!.Value, ct);
            var day = await DayAsync(level, Today(now), ct);
            if (day.Cards >= LevelRules.CardsPerDay) continue;
            var before = LevelRules.LevelOf(level.Points);
            day.Cards++;
            day.Bonus += LevelRules.CardBonus;
            level.Points += LevelRules.CardBonus;
            await CheerAsync(level, before, card.ConversationId, ct);
        }
        await db.SaveChangesAsync(ct);
    }

    private static bool Meets(PomodoroDay d) => d.GoalMinutes > 0 && d.Seconds >= d.GoalMinutes * 60;

    private void Credit(PomodoroLevel level, Dictionary<DateOnly, PomodoroDay> days, Dictionary<(Guid, DateOnly), int> byLesson, PomodoroFocus row)
    {
        var from = row.EndedAt.AddSeconds(-row.Seconds);
        if (from < level.CountedUntil) from = level.CountedUntil;
        while (from < row.EndedAt)
        {
            var date = Today(from);
            var midnight = StartOf(date.AddDays(1));
            var to = midnight < row.EndedAt ? midnight : row.EndedAt;
            if (!days.TryGetValue(date, out var day)) days[date] = day = NewDay(level, date);
            var seconds = Math.Min(LevelRules.DayCap - day.Seconds, (int)(to - from).TotalSeconds);
            day.Seconds += seconds;
            if (row.LessonId is { } lesson && seconds > 0) byLesson[(lesson, date)] = byLesson.GetValueOrDefault((lesson, date)) + seconds;
            from = to;
        }
        if (row.EndedAt > level.CountedUntil) level.CountedUntil = row.EndedAt;
    }

    private static void Total(PomodoroLevel level, IEnumerable<PomodoroDay> days)
    {
        level.Points = level.TotalSeconds = level.BestDaySeconds = level.GoalDays = level.Streak = level.BestStreak = 0;
        level.StreakEnd = null;
        foreach (var d in days.OrderBy(d => d.Day))
        {
            level.Points += d.Seconds / 60 + d.Bonus;
            level.TotalSeconds += d.Seconds;
            level.BestDaySeconds = Math.Max(level.BestDaySeconds, d.Seconds);
            if (d.GoalMet) level.GoalDays++;
            if (d.Seconds < LevelRules.StreakSeconds) continue;
            level.Streak = level.StreakEnd == d.Day.AddDays(-1) ? level.Streak + 1 : 1;
            level.StreakEnd = d.Day;
            level.BestStreak = Math.Max(level.BestStreak, level.Streak);
        }
    }

    /// <summary> Bugünün hedefi yalnızca büyür: küçültmek ya da zaten çalışılmış süreyi hedef yapmak yarından geçerlidir. </summary>
    public async Task GoalAsync(Guid user, int minutes, Func<PomodoroLevel, int> live, DateTime now, CancellationToken ct)
    {
        var today = Today(now);
        var level = await LevelAsync(user, ct);
        var day = await DayAsync(level, today, ct);
        if (level.GoalFrom < today) level.PreviousGoalMinutes = level.GoalMinutes;
        var atOnce = !day.GoalMet && minutes > day.GoalMinutes && minutes * 60 > day.Seconds + live(level);
        if (atOnce) day.GoalMinutes = minutes;
        level.GoalMinutes = minutes;
        level.GoalFrom = atOnce || minutes == day.GoalMinutes ? today : today.AddDays(1);
    }

    /// <summary> Odanın hedefi değişirken çağrılır; bu haftanın bonus hedefi de yalnızca büyür. </summary>
    public async Task WeekGoalAsync(PomodoroRoom room, int minutes, int liveSeconds, DateTime now, CancellationToken ct)
    {
        var week = await WeekRowAsync(room, now, ct);
        if (week.Met || minutes <= week.GoalMinutes) return;
        var worked = (await WorkedAsync(room.ConversationId, week.Monday, ct)).Values.Sum();
        if (minutes * 60L > worked + liveSeconds) week.GoalMinutes = minutes;
    }

    private async Task WeekAsync(PomodoroRoom room, DateTime now, CancellationToken ct)
    {
        var week = await WeekRowAsync(room, now, ct);
        var worked = await WorkedAsync(room.ConversationId, week.Monday, ct);
        if (!week.Met && week.GoalMinutes > 0 && worked.Values.Sum() >= week.GoalMinutes * 60L)
        {
            week.Met = true;
            pulse.Say(room.ConversationId, "Grubun haftalık hedefi tamamlandı");
        }
        if (week.Met)
        {
            foreach (var user in worked.Where(w => w.Value >= LevelRules.WeekShareSeconds).Select(w => w.Key))
            {
                var level = await LevelAsync(user, ct);
                if (level.WeekBonusOn >= week.Monday) continue;
                var before = LevelRules.LevelOf(level.Points);
                (await DayAsync(level, Today(now), ct)).Bonus += LevelRules.WeekBonus;
                level.Points += LevelRules.WeekBonus;
                level.WeekBonusOn = week.Monday;
                level.WeekBonuses++;
                await CheerAsync(level, before, room.ConversationId, ct);
            }
        }
        await db.SaveChangesAsync(ct);
    }

    // Ekrandaki grup toplamıyla aynı ölçü: şu anki üyelerin bu odadaki süresi.
    private Task<Dictionary<Guid, long>> WorkedAsync(Guid id, DateOnly monday, CancellationToken ct)
    {
        var since = StartOf(monday);
        return db.PomodoroFocus.Where(f => f.ConversationId == id && f.EndedAt >= since &&
                db.ConversationMembers.Any(m => m.ConversationId == id && m.UserId == f.UserId && m.LeftAt == null))
            .GroupBy(f => f.UserId).Select(g => new { g.Key, Seconds = g.Sum(f => (long)f.Seconds) })
            .ToDictionaryAsync(g => g.Key, g => g.Seconds, ct);
    }

    private async Task CheerAsync(PomodoroLevel level, int before, Guid room, CancellationToken ct)
    {
        var now = LevelRules.LevelOf(level.Points);
        if (now > before) pulse.Say(room, $"{await NameAsync(level.UserId, ct)} {now}. seviyeye çıktı: {LevelRules.Ladder[now - 1].Name}");
    }

    private async Task<PomodoroLevel> LevelAsync(Guid user, CancellationToken ct)
    {
        if (await db.PomodoroLevels.FindAsync([user], ct) is { } level) return level;
        level = new PomodoroLevel { UserId = user, CountedUntil = DateTime.UnixEpoch };
        db.PomodoroLevels.Add(level);
        return level;
    }

    private async Task<PomodoroDay> DayAsync(PomodoroLevel level, DateOnly date, CancellationToken ct) =>
        await db.PomodoroDays.FindAsync([level.UserId, date], ct) ?? NewDay(level, date);

    private PomodoroDay NewDay(PomodoroLevel level, DateOnly date) =>
        db.PomodoroDays.Add(new PomodoroDay { UserId = level.UserId, Day = date, GoalMinutes = GoalOn(level, date) }).Entity;

    private async Task<PomodoroWeek> WeekRowAsync(PomodoroRoom room, DateTime now, CancellationToken ct)
    {
        var monday = Monday(Today(now));
        return await db.PomodoroWeeks.FindAsync([room.ConversationId, monday], ct) ??
            db.PomodoroWeeks.Add(new PomodoroWeek { ConversationId = room.ConversationId, Monday = monday, GoalMinutes = room.WeeklyGoalMinutes }).Entity;
    }

    private Task<string> NameAsync(Guid user, CancellationToken ct) =>
        db.Users.Where(u => u.Id == user).Select(u => u.Username).FirstAsync(ct);
}
