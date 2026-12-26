using System.Collections.Concurrent;
using System.Security.Claims;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;
using Microsoft.AspNetCore.RateLimiting;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Services.Calls;
using Mimir.Api.Services.Conversations;
using Mimir.Api.Services.Pomodoro;

namespace Mimir.Api.Controllers;

/// <summary> Grup araması. Oturum kimliğini istemci üretir; ses ve görüntü sunucudan geçmez. </summary>
[ApiController]
[Route("api/groups/{id:guid}/call")]
[Authorize]
public class GroupCallController(
    MimirDbContext db,
    IConversationService convs,
    GroupCallService calls,
    PomodoroService rooms,
    RoomPulse pulse) : ControllerBase
{
    private static readonly TimeSpan NoticeGap = TimeSpan.FromMinutes(10);
    private static readonly ConcurrentDictionary<Guid, DateTime> LastNotice = new();

    private Guid Me => Guid.Parse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub")!);

    [HttpGet]
    public async Task<IActionResult> State(Guid id, CancellationToken ct) =>
        await IsMember(id, ct) ? Ok(new GroupCallStateDto(id, calls.Participants(id))) : NotFound();

    [HttpPost("{session:guid}")]
    [EnableRateLimiting("call-beat")]
    public async Task<IActionResult> Join(Guid id, Guid session, CancellationToken ct)
    {
        if (!await IsMember(id, ct)) return NotFound();
        var name = await db.Users.Where(u => u.Id == Me).Select(u => u.Username).FirstAsync(ct);
        var (state, opened) = await calls.JoinAsync(id, Me, name, session);
        if (state is null) return Conflict(new { error = "call_full", max = GroupCallService.MaxParticipants });
        await rooms.AnnounceAsync(id, ct);
        if (opened) await TellOthers(id, name, ct);
        return Ok(state);
    }

    [HttpPut("{session:guid}")]
    [EnableRateLimiting("call-beat")]
    public async Task<IActionResult> Beat(Guid id, Guid session, [FromBody] GroupCallBeatRequest req, CancellationToken ct)
    {
        var (state, refused) = await calls.BeatAsync(id, Me, session, req);
        if (state is null) return NotFound();
        await rooms.SeenAsync(id, Me, ct);
        return refused switch
        {
            null => Ok(state),
            "camera_full" => Conflict(new { error = refused, max = GroupCallService.MaxCameras }),
            _ => Conflict(new { error = refused }),
        };
    }

    [HttpDelete("{session:guid}")]
    public async Task<IActionResult> Leave(Guid id, Guid session, CancellationToken ct)
    {
        await calls.LeaveAsync(id, Me, session);
        if (await IsMember(id, ct)) await rooms.AnnounceAsync(id, ct);
        return NoContent();
    }

    // Açık metin kabul edilmez: sunucu ses anahtarının parmak izini değiştirebilirdi.
    [HttpPost("{session:guid}/signal")]
    [EnableRateLimiting("call-signal")]
    public async Task<IActionResult> Signal(Guid id, Guid session, [FromBody] GroupCallSignalRequest req, CancellationToken ct)
    {
        if (!MessageLimits.IsSealed(req.Payload) || req.Payload.Length > MessageLimits.MaxContentLength)
            return BadRequest(new { error = "sealed_payload_required" });
        return await calls.SignalAsync(id, Me, session, req.ToSessionId, req.Payload, ct) ? NoContent() : NotFound();
    }

    private async Task TellOthers(Guid id, string name, CancellationToken ct)
    {
        var now = DateTime.UtcNow;
        if (LastNotice.TryGetValue(id, out var last) && now - last < NoticeGap) return;
        LastNotice[id] = now;
        var focusing = await rooms.FocusingAsync(id, ct);
        var others = (await convs.GetMemberIdsAsync(id, ct)).Where(u => u != Me && !focusing.Contains(u));
        var title = await db.Conversations.Where(c => c.Id == id).Select(c => c.Name).FirstAsync(ct) ?? "Grup";
        await pulse.NotifyAsync(others, id, "call", title, $"{name} aramayı başlattı. İstersen katıl.");
    }

    private async Task<bool> IsMember(Guid id, CancellationToken ct) =>
        await convs.GetActiveMemberAsync(id, Me, ct) is not null &&
        await db.Conversations.AnyAsync(c => c.Id == id && c.Type == ConversationType.Group, ct);
}
