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
using Mimir.Api.Services.Conversations;
using Mimir.Api.Services.Pomodoro;

namespace Mimir.Api.Controllers;

/// <summary> Pomodoro grubunun odası. Bütün yazma uçları güncel oda durumunu döner. </summary>
[ApiController]
[Route("api/pomodoro")]
[Authorize]
public class PomodoroController(
    MimirDbContext db,
    IConversationService convs,
    PomodoroService rooms,
    BoardService board,
    CalendarService calendar,
    LogbookService logbook,
    RoomPulse pulse,
    IHubContext<DmHub> hub) : ControllerBase
{
    // Serbest metin kabul edilmez: tezahürat herkesin ekranında uçuşur.
    private static readonly string[] Cheers = ["ates", "cekic", "kuzgun", "boynuz", "kuyu", "gemi"];

    private Guid Me => Guid.Parse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub")!);

    // GET /api/pomodoro/notice — push ile uyanan telefon son oda bildirimini alır
    [HttpGet("notice")]
    public IActionResult Notice() => pulse.NoticeOf(Me) is { } notice ? Ok(notice) : NoContent();

    [HttpGet("{id:guid}")]
    public Task<IActionResult> State(Guid id, CancellationToken ct) => Reply(id, ct);

    // POST /api/pomodoro/{id}/seen — oda ekranı açıkken düzenli gelir
    [HttpPost("{id:guid}/seen")]
    public async Task<IActionResult> Seen(Guid id, CancellationToken ct)
    {
        await rooms.SeenAsync(id, Me, ct);
        return await Reply(id, ct);
    }

    [HttpPost("{id:guid}/seat")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> Join(Guid id, CancellationToken ct) => AsMember(id, () => rooms.JoinAsync(id, Me, ct), ct);

    [HttpDelete("{id:guid}/seat")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> Leave(Guid id, CancellationToken ct) => AsMember(id, () => rooms.LeaveAsync(id, Me, ct), ct);

    [HttpPut("{id:guid}/goal")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> Goal(Guid id, [FromBody] PomodoroGoalRequest req, CancellationToken ct) =>
        AsMember(id, () => rooms.GoalAsync(id, Me, req, ct), ct);

    [HttpPut("{id:guid}/goal/result")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> GoalResult(Guid id, [FromBody] PomodoroGoalResultRequest req, CancellationToken ct) =>
        AsMember(id, () => rooms.GoalResultAsync(id, Me, req.Done, ct), ct);

    // ───── Kişinin kendi listesi: yalnızca Me'nin kayıtlarına dokunur ─────

    [HttpPut("{id:guid}/lesson")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> PickLesson(Guid id, [FromBody] PomodoroPickLessonRequest req, CancellationToken ct) =>
        AsMember(id, () => rooms.PickLessonAsync(id, Me, req.LessonId, ct), ct);

    [HttpPost("{id:guid}/lessons")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> AddLesson(Guid id, [FromBody] PomodoroLessonRequest req, CancellationToken ct) =>
        AsMember(id, () => rooms.ListAsync(id, Me, (list, _) => list.AddLessonAsync(Me, req.Name, ct), ct), ct);

    [HttpPut("{id:guid}/lessons/{lessonId:guid}")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> RenameLesson(Guid id, Guid lessonId, [FromBody] PomodoroLessonRequest req, CancellationToken ct) =>
        AsMember(id, () => rooms.ListAsync(id, Me, (list, _) => list.RenameLessonAsync(Me, lessonId, req.Name, ct), ct), ct);

    [HttpDelete("{id:guid}/lessons/{lessonId:guid}")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> DeleteLesson(Guid id, Guid lessonId, CancellationToken ct) =>
        AsMember(id, () => rooms.ListAsync(id, Me, (list, _) => list.DeleteLessonAsync(Me, lessonId, ct), ct), ct);

    [HttpPost("{id:guid}/tasks")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> AddTask(Guid id, [FromBody] PomodoroTaskRequest req, CancellationToken ct) =>
        AsMember(id, () => rooms.ListAsync(id, Me, (list, _) => list.AddTaskAsync(Me, req.Text, req.LessonId, ct), ct), ct);

    [HttpPut("{id:guid}/tasks/{taskId:guid}")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> TickTask(Guid id, Guid taskId, [FromBody] PomodoroTaskDoneRequest req, CancellationToken ct) =>
        AsMember(id, () => rooms.ListAsync(id, Me, (list, now) => list.TickAsync(Me, taskId, req.Done, now, ct), ct), ct);

    [HttpDelete("{id:guid}/tasks/{taskId:guid}")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> DeleteTask(Guid id, Guid taskId, CancellationToken ct) =>
        AsMember(id, () => rooms.ListAsync(id, Me, (list, _) => list.DeleteTaskAsync(Me, taskId, ct), ct), ct);

    [HttpPost("{id:guid}/tasks/clear")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> ClearTasks(Guid id, [FromBody] PomodoroClearTasksRequest req, CancellationToken ct) =>
        AsMember(id, () => rooms.ListAsync(id, Me, (list, _) => list.ClearDoneAsync(Me, req.LessonId, ct), ct), ct);

    // ───── Ortak pano: bütün üyeler görür ve değiştirir; pano uçları panoyu döner ─────

    [HttpGet("{id:guid}/board")]
    public async Task<IActionResult> Board(Guid id, CancellationToken ct) =>
        await IsRoomMember(id, ct) ? Ok(await board.ReadAsync(id, Me, ct)) : NotFound();

    [HttpPost("{id:guid}/cards")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> AddCard(Guid id, [FromBody] PomodoroCardRequest req, CancellationToken ct) =>
        OnBoard(id, async (b, now) => (await b.AddAsync(id, Me, req, now, ct)).Error, ct);

    [HttpPut("{id:guid}/cards/{cardId:guid}")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> EditCard(Guid id, Guid cardId, [FromBody] PomodoroCardRequest req, CancellationToken ct) =>
        OnBoard(id, (b, now) => b.EditAsync(id, Me, cardId, req, now, ct), ct);

    [HttpPut("{id:guid}/cards/{cardId:guid}/state")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> MoveCard(Guid id, Guid cardId, [FromBody] PomodoroCardMoveRequest req, CancellationToken ct) =>
        OnBoard(id, (b, now) => b.MoveAsync(id, Me, cardId, req.State, now, ct), ct);

    [HttpDelete("{id:guid}/cards/{cardId:guid}")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> DeleteCard(Guid id, Guid cardId, CancellationToken ct) =>
        OnBoard(id, (b, _) => b.DeleteAsync(id, Me, cardId, ct), ct);

    private async Task<IActionResult> OnBoard(Guid id, Func<BoardService, DateTime, Task<string?>> change, CancellationToken ct)
    {
        if (!await IsRoomMember(id, ct)) return NotFound();
        return await rooms.BoardAsync(id, change, ct) switch
        {
            null => Ok(await board.ReadAsync(id, Me, ct)),
            BoardService.Gone => NotFound(new { error = BoardService.Gone }),
            var error => BadRequest(new { error }),
        };
    }

    // GET /api/pomodoro/{id}/logbook?month=2026-12 — ay verilmezse içinde bulunulan ay
    [HttpGet("{id:guid}/logbook")]
    public async Task<IActionResult> Logbook(Guid id, [FromQuery] string? month, CancellationToken ct)
    {
        if (!await IsRoomMember(id, ct)) return NotFound();
        var now = DateTime.UtcNow;
        var first = LevelService.Today(now);
        first = first.AddDays(1 - first.Day);
        if (month is not null && (!DateOnly.TryParseExact(month + "-01", "yyyy-MM-dd", out first) || first.Year is < 2020 or > 2100))
            return BadRequest(new { error = "invalid_time" });
        return Ok(await logbook.ReadAsync(id, first, now, ct));
    }

    // Kişinin kendi günlük çalışma hedefi; 0 hedefi kaldırır.
    [HttpPut("{id:guid}/daily-goal")]
    [EnableRateLimiting("room-write")]
    public async Task<IActionResult> DailyGoal(Guid id, [FromBody] PomodoroDailyGoalRequest req, CancellationToken ct) =>
        req.Minutes is > 0 and < LevelRules.MinGoal
            ? BadRequest(new { error = "invalid_goal" })
            : await AsMember(id, () => rooms.DailyGoalAsync(id, Me, req.Minutes, ct), ct);

    // Boş duran sayacı odadaki herkes başlatabilir; oda yöneticiyi beklemesin.
    [HttpPost("{id:guid}/start")]
    [EnableRateLimiting("room-write")]
    public async Task<IActionResult> Start(Guid id, CancellationToken ct)
    {
        var idle = await db.PomodoroRooms.AnyAsync(r => r.ConversationId == id && r.Phase == PomodoroPhase.Idle, ct);
        var seated = await db.PomodoroSeats.AnyAsync(s => s.ConversationId == id && s.UserId == Me, ct);
        return idle && seated
            ? await AsMember(id, () => rooms.StartAsync(id, ct), ct)
            : await AsManager(id, () => rooms.StartAsync(id, ct), ct);
    }

    [HttpPost("{id:guid}/pause")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> Pause(Guid id, CancellationToken ct) => AsManager(id, () => rooms.PauseAsync(id, ct), ct);

    [HttpPost("{id:guid}/skip")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> Skip(Guid id, CancellationToken ct) => AsManager(id, () => rooms.SkipAsync(id, ct), ct);

    [HttpPost("{id:guid}/stop")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> Stop(Guid id, CancellationToken ct) => AsManager(id, () => rooms.StopAsync(id, ct), ct);

    [HttpPut("{id:guid}/settings")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> Settings(Guid id, [FromBody] PomodoroSettingsRequest req, CancellationToken ct) =>
        AsManager(id, () => rooms.SettingsAsync(id, req, ct), ct);

    [HttpPut("{id:guid}/music")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> Music(Guid id, [FromBody] PomodoroMusicRequest req, CancellationToken ct) =>
        AsMember(id, () => rooms.MusicAsync(id, Me, req, ct), ct);

    // ───── Takvim: üyeler görür ve katılır, sayacı yönetenler oturum koyar ─────

    [HttpGet("{id:guid}/calendar")]
    public async Task<IActionResult> Calendar(Guid id, CancellationToken ct) =>
        await IsRoomMember(id, ct) ? Ok(await calendar.ReadAsync(id, Me, DateTime.UtcNow, ct)) : NotFound();

    [HttpPost("{id:guid}/calendar")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> AddSession(Guid id, [FromBody] PomodoroSessionRequest req, CancellationToken ct) =>
        OnCalendar(id, true, () => rooms.AddSessionAsync(id, Me, req, ct), ct);

    [HttpDelete("{id:guid}/calendar/{sessionId:guid}")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> DeleteSession(Guid id, Guid sessionId, CancellationToken ct) =>
        OnCalendar(id, true, () => rooms.OnSessionAsync(id, sessionId, (s, _) => calendar.Delete(s), ct), ct);

    [HttpPut("{id:guid}/calendar/{sessionId:guid}/vote")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> Vote(Guid id, Guid sessionId, [FromBody] PomodoroVoteRequest req, CancellationToken ct) =>
        OnCalendar(id, false, () => rooms.OnSessionAsync(id, sessionId, (s, now) => calendar.VoteAsync(s, Me, req.Joining, now, ct), ct), ct);

    [HttpPost("{id:guid}/calendar/{sessionId:guid}/start")]
    [EnableRateLimiting("room-write")]
    public Task<IActionResult> StartSession(Guid id, Guid sessionId, CancellationToken ct) =>
        OnCalendar(id, true, () => rooms.StartSessionAsync(id, sessionId, ct), ct);

    private async Task<IActionResult> OnCalendar(Guid id, bool manage, Func<Task<string?>> change, CancellationToken ct)
    {
        if (await convs.GetActiveMemberAsync(id, Me, ct) is not { } me || !await IsRoomMember(id, ct)) return NotFound();
        if (manage && me.Role == ConversationMemberRole.Member && !me.CanRunTimer) return Forbid();
        return await change() switch
        {
            null => Ok(await calendar.ReadAsync(id, Me, DateTime.UtcNow, ct)),
            CalendarService.Gone => NotFound(new { error = CalendarService.Gone }),
            var error => BadRequest(new { error }),
        };
    }

    // Sayacı kimlerin yöneteceğini yalnızca grup yöneticisi seçer.
    [HttpPut("{id:guid}/managers/{userId:guid}")]
    [EnableRateLimiting("room-write")]
    public async Task<IActionResult> Manager(Guid id, Guid userId, [FromBody] PomodoroManagerRequest req, CancellationToken ct)
    {
        if (await convs.GetActiveMemberAsync(id, Me, ct) is not { } me) return NotFound();
        if (me.Role == ConversationMemberRole.Member) return Forbid();
        if (await convs.GetActiveMemberAsync(id, userId, ct) is not { } target) return NotFound();
        target.CanRunTimer = req.CanRunTimer;
        await db.SaveChangesAsync(ct);
        await rooms.AnnounceAsync(id, ct);
        return await Reply(id, ct);
    }

    [HttpPost("{id:guid}/cheer")]
    [EnableRateLimiting("room-cheer")]
    public async Task<IActionResult> Cheer(Guid id, [FromBody] PomodoroCheerRequest req, CancellationToken ct)
    {
        if (!Cheers.Contains(req.Emoji)) return BadRequest(new { error = "invalid_emoji" });
        if (!await IsRoomMember(id, ct)) return NotFound();
        var name = await db.Users.Where(u => u.Id == Me).Select(u => u.Username).FirstAsync(ct);
        await hub.Clients.Groups(await convs.GetLiveGroupsAsync(id, ct))
            .SendAsync("PomodoroCheer", new PomodoroCheerEvent(id, Me, name, req.Emoji), ct);
        return NoContent();
    }

    private async Task<bool> IsRoomMember(Guid id, CancellationToken ct) =>
        await convs.GetActiveMemberAsync(id, Me, ct) is not null &&
        await db.PomodoroRooms.AnyAsync(r => r.ConversationId == id, ct);

    private async Task<IActionResult> AsMember(Guid id, Func<Task> action, CancellationToken ct)
    {
        if (!await IsRoomMember(id, ct)) return NotFound();
        await action();
        return await Reply(id, ct);
    }

    private async Task<IActionResult> AsMember(Guid id, Func<Task<string?>> action, CancellationToken ct)
    {
        if (!await IsRoomMember(id, ct)) return NotFound();
        return await action() switch
        {
            null => await Reply(id, ct),
            LessonService.Gone => NotFound(new { error = LessonService.Gone }),
            BoardService.Gone => NotFound(new { error = BoardService.Gone }),
            var error => BadRequest(new { error }),
        };
    }

    private async Task<IActionResult> AsManager(Guid id, Func<Task> action, CancellationToken ct)
    {
        if (await convs.GetActiveMemberAsync(id, Me, ct) is not { } me) return NotFound();
        if (me.Role == ConversationMemberRole.Member && !me.CanRunTimer) return Forbid();
        return await AsMember(id, action, ct);
    }

    private async Task<IActionResult> Reply(Guid id, CancellationToken ct) =>
        await rooms.StateAsync(id, Me, ct) is { } state ? Ok(state) : NotFound();
}
