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
using Mimir.Api.Services.Push;
using Mimir.Api.Services.Security;

namespace Mimir.Api.Controllers;

/// <summary> Grup araması ve iki arkadaşın birebir araması. Oturum kimliğini istemci üretir; ses ve görüntü sunucudan geçmez. </summary>
[ApiController]
[Route("api/groups/{id:guid}/call")]
[Authorize]
public class GroupCallController(
    MimirDbContext db,
    IServiceScopeFactory scopes,
    GroupCallService calls,
    IFriendshipChecker friends,
    ILogger<GroupCallController> logger) : ControllerBase
{
    private static readonly TimeSpan NoticeGap = TimeSpan.FromMinutes(10);
    private static readonly ConcurrentDictionary<Guid, DateTime> LastNotice = new();

    private Guid Me => Guid.Parse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub")!);

    [HttpGet]
    public async Task<IActionResult> State(Guid id, CancellationToken ct) =>
        await SeatAsync(id, ct) is not null ? Ok(new GroupCallStateDto(id, calls.Participants(id))) : NotFound();

    [HttpPost("{session:guid}")]
    [EnableRateLimiting("call-beat")]
    public async Task<IActionResult> Join(Guid id, Guid session, CancellationToken ct)
    {
        if (await SeatAsync(id, ct) is not { } seat) return NotFound();
        var (state, opened) = calls.Join(id, Me, seat.Name, session, seat.Friend);
        if (state is null && calls.HasEnded(session)) return NotFound(new { error = "ended" });
        if (state is null) return Conflict(new { error = "call_full", max = GroupCallService.MaxParticipants });
        // Üyelik sorulurken gruptan çıkarılan, çıkarma işleminden sonra girmiş olabilir.
        if (await SeatAsync(id, ct) is null)
        {
            calls.RemoveUser(id, Me);
            return NotFound();
        }
        if (opened && seat.Friend is { } friend) Later(s => s.GetRequiredService<IPushDispatcher>().SendIncomingCallSignalAsync(friend, CancellationToken.None));
        else if (opened) TellOthers(id, Me, seat.Name);
        return Ok(state);
    }

    [HttpPost("decline")]
    public IActionResult Decline(Guid id)
    {
        calls.Decline(id, Me);
        return NoContent();
    }

    [HttpPut("{session:guid}")]
    [EnableRateLimiting("call-beat")]
    public IActionResult Beat(Guid id, Guid session, [FromBody] GroupCallBeatRequest req)
    {
        var me = Me;
        var (state, refused, note) = calls.Beat(id, me, session, req);
        if (state is null && calls.HasEnded(session)) return NotFound(new { error = "ended" });
        if (state is null) return refused is null ? NotFound() : NotFound(new { error = refused });
        if (note) Later(s => s.GetRequiredService<PomodoroService>().SeenAsync(id, me));
        return refused switch
        {
            null => Ok(state),
            "camera_full" => Conflict(new { error = refused, max = GroupCallService.MaxCameras }),
            _ => Conflict(new { error = refused }),
        };
    }

    [HttpDelete("{session:guid}")]
    public IActionResult Leave(Guid id, Guid session)
    {
        calls.Leave(id, Me, session);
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

    private sealed record Seat(string Name, Guid? Friend);

    /// <summary> Grubun etkin üyesi değilse ya da karşısındaki artık arkadaşı değilse null. Friend yalnızca birebir sohbette dolar. </summary>
    private async Task<Seat?> SeatAsync(Guid id, CancellationToken ct)
    {
        var me = Me;
        var row = await (from m in db.ConversationMembers
                         where m.ConversationId == id && m.UserId == me && m.LeftAt == null
                         join c in db.Conversations on m.ConversationId equals c.Id
                         join u in db.Users on m.UserId equals u.Id
                         select new
                         {
                             u.Username,
                             c.Type,
                             Friend = db.ConversationMembers.Where(o => o.ConversationId == id && o.UserId != me)
                                 .Select(o => (Guid?)o.UserId).FirstOrDefault(),
                         }).AsNoTracking().FirstOrDefaultAsync(ct);
        if (row is null) return null;
        if (row.Type == ConversationType.Group) return new Seat(row.Username, null);
        return row.Friend is { } friend && await friends.AreAcceptedAsync(me, friend, ct) ? new Seat(row.Username, friend) : null;
    }
}
