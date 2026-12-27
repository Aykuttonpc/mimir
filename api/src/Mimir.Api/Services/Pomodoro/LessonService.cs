using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.Services.Pomodoro;

/// <summary>
/// Kişinin dersleri ve hedefleri (docs/adr/030). Yazan çağrılar <see cref="PomodoroService"/> kilidinin içinden
/// gelir; olmazsa hata kodu dönerler ve hiçbir şeyi değiştirmezler.
/// </summary>
public class LessonService(MimirDbContext db)
{
    public const int MaxLessons = 20;
    public const int MaxTasks = 200;
    public const string Gone = "list_item_gone";
    private const string Blank = "invalid_name";

    /// <param name="live"> Ders başına süren odağın, henüz deftere yazılmamış saniyesi. </param>
    public async Task<PomodoroLessonsDto> ReadAsync(Guid me, PomodoroSeat? seat, Dictionary<Guid, (int Week, int Total)> live, DateTime now, CancellationToken ct)
    {
        var monday = LevelService.Monday(LevelService.Today(now));
        var lessons = await db.PomodoroLessons.AsNoTracking().Where(l => l.UserId == me).OrderBy(l => l.CreatedAt).ToListAsync(ct);
        var tasks = await db.PomodoroTasks.AsNoTracking().Where(t => t.UserId == me).OrderBy(t => t.CreatedAt).ToListAsync(ct);
        var worked = await db.PomodoroLessonDays
            .Where(d => db.PomodoroLessons.Any(l => l.Id == d.LessonId && l.UserId == me))
            .GroupBy(d => d.LessonId)
            .Select(g => new { g.Key, Week = g.Sum(d => d.Day >= monday ? d.Seconds : 0), Total = g.Sum(d => d.Seconds) })
            .ToDictionaryAsync(g => g.Key, ct);
        return new PomodoroLessonsDto(
            lessons.ConvertAll(l =>
            {
                var done = worked.GetValueOrDefault(l.Id);
                var running = live.GetValueOrDefault(l.Id);
                return new PomodoroLessonDto(l.Id, l.Name, (done?.Week ?? 0) + running.Week, (done?.Total ?? 0) + running.Total);
            }),
            tasks.Where(t => t.DoneAt is null).Concat(tasks.Where(t => t.DoneAt is not null).OrderByDescending(t => t.DoneAt))
                .Select(t => new PomodoroTaskDto(t.Id, t.LessonId, t.Text, t.DoneAt is not null)).ToList(),
            seat?.LessonId, seat?.TaskId, MaxLessons, MaxTasks);
    }

    // Kimlik tek başına yetmez: başkasının kaydı yokmuş gibi davranılır.
    public Task<PomodoroLesson?> LessonAsync(Guid me, Guid id, CancellationToken ct) =>
        db.PomodoroLessons.FirstOrDefaultAsync(l => l.Id == id && l.UserId == me, ct);

    public Task<PomodoroTask?> TaskAsync(Guid me, Guid id, CancellationToken ct) =>
        db.PomodoroTasks.FirstOrDefaultAsync(t => t.Id == id && t.UserId == me, ct);

    public async Task<string?> AddLessonAsync(Guid me, string name, CancellationToken ct)
    {
        if (Clean(name) is not { } clean) return Blank;
        if (await db.PomodoroLessons.CountAsync(l => l.UserId == me, ct) >= MaxLessons) return "too_many_lessons";
        db.PomodoroLessons.Add(new PomodoroLesson { UserId = me, Name = clean });
        return null;
    }

    public async Task<string?> RenameLessonAsync(Guid me, Guid id, string name, CancellationToken ct)
    {
        if (Clean(name) is not { } clean) return Blank;
        if (await LessonAsync(me, id, ct) is not { } lesson) return Gone;
        lesson.Name = clean;
        return null;
    }

    public async Task<string?> DeleteLessonAsync(Guid me, Guid id, CancellationToken ct)
    {
        if (await LessonAsync(me, id, ct) is not { } lesson) return Gone;
        await DeleteAsync(me, await db.PomodoroTasks.Where(t => t.UserId == me && t.LessonId == id).ToListAsync(ct), ct);
        await foreach (var seat in db.PomodoroSeats.Where(s => s.UserId == me && s.LessonId == id).AsAsyncEnumerable().WithCancellation(ct)) seat.LessonId = null;
        db.PomodoroLessons.Remove(lesson);
        return null;
    }

    public async Task<string?> AddTaskAsync(Guid me, string text, Guid? lesson, CancellationToken ct)
    {
        if (Clean(text) is not { } clean) return Blank;
        if (lesson is { } id && await LessonAsync(me, id, ct) is null) return Gone;
        if (await db.PomodoroTasks.CountAsync(t => t.UserId == me, ct) >= MaxTasks) return "too_many_tasks";
        db.PomodoroTasks.Add(new PomodoroTask { UserId = me, LessonId = lesson, Text = clean });
        return null;
    }

    /// <summary> Hedef şu an bir odada seçiliyse oradaki sonucu da değişir; tur sonunda yeniden sorulmaz. </summary>
    public async Task<string?> TickAsync(Guid me, Guid id, bool done, DateTime now, CancellationToken ct)
    {
        if (await TaskAsync(me, id, ct) is not { } task) return Gone;
        if (done == task.DoneAt is not null) return null;
        task.DoneAt = done ? now : null;
        await foreach (var seat in db.PomodoroSeats.Where(s => s.UserId == me && s.TaskId == id).AsAsyncEnumerable().WithCancellation(ct)) seat.GoalDone = done ? true : null;
        return null;
    }

    public async Task<string?> DeleteTaskAsync(Guid me, Guid id, CancellationToken ct)
    {
        if (await TaskAsync(me, id, ct) is not { } task) return Gone;
        await DeleteAsync(me, [task], ct);
        return null;
    }

    public async Task<string?> ClearDoneAsync(Guid me, Guid? lesson, CancellationToken ct)
    {
        await DeleteAsync(me, await db.PomodoroTasks.Where(t => t.UserId == me && t.LessonId == lesson && t.DoneAt != null).ToListAsync(ct), ct);
        return null;
    }

    // Silinen hedef, seçili olduğu odada grubun ekranında da kalmasın.
    private async Task DeleteAsync(Guid me, List<PomodoroTask> tasks, CancellationToken ct)
    {
        var ids = tasks.ConvertAll(t => (Guid?)t.Id);
        await foreach (var seat in db.PomodoroSeats.Where(s => s.UserId == me && ids.Contains(s.TaskId)).AsAsyncEnumerable().WithCancellation(ct))
        {
            seat.Goal = null;
            seat.GoalDone = null;
            seat.TaskId = null;
        }
        db.PomodoroTasks.RemoveRange(tasks);
    }

    public async Task CreditAsync(Dictionary<(Guid Lesson, DateOnly Day), int> worked, CancellationToken ct)
    {
        foreach (var ((lesson, date), seconds) in worked)
        {
            var day = await db.PomodoroLessonDays.FindAsync([lesson, date], ct) ??
                db.PomodoroLessonDays.Add(new PomodoroLessonDay { LessonId = lesson, Day = date }).Entity;
            day.Seconds += seconds;
        }
    }

    // Veritabanı metinde sıfır karakterini kabul etmez, satır sonu da listeyi bozar.
    internal static string? Clean(string text)
    {
        var clean = string.Concat(text.Where(c => !char.IsControl(c))).Trim();
        return clean.Length == 0 ? null : clean;
    }
}
