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
    IServiceScopeFactory scopes,
    GroupCallService calls,
    ILogger<GroupCallController> logger) : ControllerBase
{
    private static readonly TimeSpan NoticeGap = TimeSpan.FromMinutes(10);
    private static readonly ConcurrentDictionary<Guid, DateTime> LastNotice = new();

    private Guid Me => Guid.Parse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub")!);

    [HttpGet]
    public async Task<IActionResult> State(Guid id, CancellationToken ct) =>
        await MemberName(id, ct) is not null ? Ok(new GroupCallStateDto(id, calls.Participants(id))) : NotFound();

    [HttpPost("{session:guid}")]
    [EnableRateLimiting("call-beat")]
    public async Task<IActionResult> Join(Guid id, Guid session, CancellationToken ct)
    {
        if (await MemberName(id, ct) is not { } name) return NotFound();
        var (state, opened) = calls.Join(id, Me, name, session);
        if (state is null) return Conflict(new { error = "call_full", max = GroupCallService.MaxParticipants });
        // Üyelik sorulurken gruptan çıkarılan, çıkarma işleminden sonra girmiş olabilir.
        if (await MemberName(id, ct) is null)
        {
            calls.RemoveUser(id, Me);
            return NotFound();
        }
        Later(s => s.GetRequiredService<PomodoroService>().AnnounceAsync(id));
        if (opened) TellOthers(id, Me, name);
        return Ok(state);
    }

    [HttpPut("{session:guid}")]
    [EnableRateLimiting("call-beat")]
    public IActionResult Beat(Guid id, Guid session, [FromBody] GroupCallBeatRequest req)
    {
        var me = Me;
        var (state, refused) = calls.Beat(id, me, session, req);
        if (state is null) return NotFound();
        Later(s => s.GetRequiredService<PomodoroService>().SeenAsync(id, me));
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
        calls.Leave(id, Me, session);
        if (await MemberName(id, ct) is not null) Later(s => s.GetRequiredService<PomodoroService>().AnnounceAsync(id));
        return NoContent();
    }

    // Açık metin kabul edilmez: sunucu ses anahtarının parmak izini değiştirebilirdi.
    [HttpPost("{session:guid}/signal")]
    [EnableRateLimiting("call-signal")]
    public IActionResult Signal(Guid id, Guid session, [FromBody] GroupCallSignalRequest req)
    {
        if (!MessageLimits.IsSealed(req.Payload) || req.Payload.Length > MessageLimits.MaxContentLength)
            return BadRequest(new { error = "sealed_payload_required" });
        return calls.Signal(id, Me, session, req.ToSessionId, req.Payload) ? NoContent() : NotFound();
    }

    private void TellOthers(Guid id, Guid me, string name)
    {
        var now = DateTime.UtcNow;
        if (LastNotice.TryGetValue(id, out var last) && now - last < NoticeGap) return;
        LastNotice[id] = now;
        Later(async s =>
        {
            var focusing = await s.GetRequiredService<PomodoroService>().FocusingAsync(id);
            var others = (await s.GetRequiredService<IConversationService>().GetMemberIdsAsync(id))
                .Where(u => u != me && !focusing.Contains(u));
            var title = await s.GetRequiredService<MimirDbContext>().Conversations
                .Where(c => c.Id == id).Select(c => c.Name).FirstAsync() ?? "Grup";
            await s.GetRequiredService<RoomPulse>().NotifyAsync(others, id, "call", title, $"{name} aramayı başlattı. İstersen katıl.");
        });
    }

    // Yan bildirimler yanıtı bekletmez: katılma ve kamera, uyandırma servisine ya da veritabanına takılmamalı.
    private void Later(Func<IServiceProvider, Task> work) => _ = Task.Run(async () =>
    {
        try
        {
            await using var scope = scopes.CreateAsyncScope();
            await work(scope.ServiceProvider);
        }
        catch (Exception ex)
        {
            logger.LogWarning("Aramanın yan bildirimi gönderilemedi: {Error}", ex.GetType().Name);
        }
    });

    /// <summary> Grubun etkin üyesi değilse null. </summary>
    private Task<string?> MemberName(Guid id, CancellationToken ct)
    {
        var me = Me;
        return (from m in db.ConversationMembers
                where m.ConversationId == id && m.UserId == me && m.LeftAt == null
                join c in db.Conversations on m.ConversationId equals c.Id
                where c.Type == ConversationType.Group
                join u in db.Users on m.UserId equals u.Id
                select u.Username).AsNoTracking().FirstOrDefaultAsync(ct);
    }
}
