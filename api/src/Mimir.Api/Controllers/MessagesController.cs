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
using Mimir.Api.Services.Photos;
using Mimir.Api.Services.Pomodoro;
using Mimir.Api.Services.Push;
using Mimir.Api.Services.Security;

namespace Mimir.Api.Controllers;

/// <summary>
/// Sprint #14: Conversation-based message API. DM ve Group aynı endpoint setini paylaşır —
/// authorization "membership" üzerinden gider, friendship gating ConversationsController.Create
/// üzerinde yapılır (mesaj göndermek için ekstra friend check yok; üye misin yeterli).
/// </summary>
[ApiController]
[Route("api/messages")]
[Authorize]
public class MessagesController : ControllerBase
{
    private readonly MimirDbContext _db;
    private readonly IMessageCrypto _crypto;
    private readonly IHubContext<DmHub> _hub;
    private readonly IConversationService _conversations;
    private readonly GroupKeyService _groupKeys;
    private readonly IPushDispatcher _push;
    private readonly PomodoroService _pomodoro;
    private readonly RoomPulse _pulse;
    private readonly PhotoStore _photos;
    private readonly ILogger<MessagesController> _logger;

    public MessagesController(
        MimirDbContext db,
        IMessageCrypto crypto,
        IHubContext<DmHub> hub,
        IConversationService conversations,
        GroupKeyService groupKeys,
        IPushDispatcher push,
        PomodoroService pomodoro,
        RoomPulse pulse,
        PhotoStore photos,
        ILogger<MessagesController> logger)
    {
        _db = db;
        _crypto = crypto;
        _hub = hub;
        _conversations = conversations;
        _groupKeys = groupKeys;
        _push = push;
        _pomodoro = pomodoro;
        _pulse = pulse;
        _photos = photos;
        _logger = logger;
    }

    private Guid CurrentUserId =>
        Guid.TryParse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub"), out var id)
            ? id
            : throw new InvalidOperationException("user_id_missing");

    // Bildirmeyen eski istemci, kullanıcının bütün kuyruğunu tek cihaz gibi görür.
    private Guid? CurrentDeviceId =>
        Guid.TryParse(Request.Headers["X-Device-Id"].FirstOrDefault(), out var id) ? id : null;

    private DeliveryOrigin Origin => new(CurrentUserId, CurrentDeviceId);

    // Sayfa başına şifreli bayt; bir baytın JSON'da altı karaktere çıkması istemcinin 10 MB sınırını aşmasın.
    private const int PendingPageBytes = 1_500_000;

    // Birebir sohbette açık metin kabul edilmez; eski ya da hatalı istemci yanlışlıkla sızdıramasın.
    // Gruba konan birebir zarf da: alıcılar grubu birebir sayıp bir daha kullanamaz hâle gelir.
    private async Task<string?> RejectionAsync(Guid conversationId, string content, CancellationToken ct)
    {
        var direct = await _db.Conversations.AnyAsync(c => c.Id == conversationId && c.Type == ConversationType.Dm, ct);
        if (direct)
            return MessageLimits.IsSealed(content) && !GroupEnvelope.IsGroup(content) ? null : "encryption_required";
        return MessageLimits.IsDirectEnvelope(content) ? "direct_envelope_in_group" : null;
    }

    // Grubun şifreleme kuralı; çağıranın işlemi içinde, üyelik değişikliğine karşı kilitli.
    private async Task<IActionResult?> RefuseAsync(Guid conversationId, string content, CancellationToken ct)
    {
        if (await _db.Conversations.AnyAsync(c => c.Id == conversationId && c.Type == ConversationType.Dm, ct))
            return null;
        await _groupKeys.LockForSendAsync(conversationId, ct);
        var refusal = await _groupKeys.CheckAsync(conversationId, CurrentUserId, CurrentDeviceId, content, ct);
        if (refusal is null) return null;
        return refusal.Permanent
            ? BadRequest(new { error = refusal.Error })
            : Conflict(new { error = refusal.Error, generation = refusal.Generation, epoch = refusal.Epoch });
    }

    // GET /api/messages/{conversationId}?before=...&limit=50
    [HttpGet("{conversationId:guid}")]
    public async Task<IActionResult> ListMessages(
        Guid conversationId,
        [FromQuery] DateTime? before,
        [FromQuery] int limit = 50,
        CancellationToken ct = default)
    {
        var me = CurrentUserId;
        if (await _conversations.GetActiveMemberAsync(conversationId, me, ct) is null)
            return Forbid();

        var query = _db.Messages
            .AsNoTracking()
            .Where(m => m.ConversationId == conversationId && m.DeletedAt == null);

        if (before.HasValue)
            query = query.Where(m => m.CreatedAt < before.Value);

        var messages = await query
            .OrderByDescending(m => m.CreatedAt)
            .Take(Math.Clamp(limit, 1, 200))
            .ToListAsync(ct);

        // Eski → yeni sıra (UI scroll için doğal)
        var dtos = messages
            .Select(m => new MessageDto(
                m.Id, m.ConversationId, m.SenderId,
                _crypto.Decrypt(m.Iv, m.Ciphertext, m.Tag),
                m.CreatedAt, m.EditedAt, m.DeletedAt))
            .Reverse()
            .ToList();

        return Ok(dtos);
    }

    // GET /api/messages/pending?limit=200&after=0 — teslim edilmeyi bekleyenler, kuyruk sırasıyla.
    // `after`: alındı bildirilemeyen (onay bekleyen) satırlar kuyruğun gerisini kapatmasın.
    [HttpGet("pending")]
    public async Task<IActionResult> Pending(
        [FromQuery] int limit = 200, [FromQuery] long after = 0, CancellationToken ct = default)
    {
        var me = CurrentUserId;
        var device = CurrentDeviceId;
        var rows = await (
            from d in _db.MessageDeliveries.AsNoTracking()
            join m in _db.Messages.AsNoTracking() on d.MessageId equals m.Id
            where d.UserId == me && d.Seq > after && (device == null || d.DeviceId == null || d.DeviceId == device)
            orderby d.Seq
            select new { d.Seq, Message = m }
        ).Take(Math.Clamp(limit, 1, 500)).ToListAsync(ct);
        var bytes = 0;
        rows = rows.TakeWhile((r, i) => (bytes += r.Message.Ciphertext.Length) <= PendingPageBytes || i == 0).ToList();

        var convIds = rows.Select(r => r.Message.ConversationId).Distinct().ToList();
        var lastRead = await _db.ConversationMembers.AsNoTracking()
            .Where(cm => cm.UserId == me && convIds.Contains(cm.ConversationId))
            .GroupBy(cm => cm.ConversationId)
            .Select(g => new { ConversationId = g.Key, LastReadAt = g.Max(x => x.LastReadAt) })
            .ToDictionaryAsync(x => x.ConversationId, x => x.LastReadAt, ct);

        var dtos = rows.Select(r =>
        {
            var m = r.Message;
            var readAt = lastRead.GetValueOrDefault(m.ConversationId);
            return new PendingMessageDto(
                r.Seq, m.Id, m.ConversationId, m.SenderId,
                m.DeletedAt is null ? _crypto.Decrypt(m.Iv, m.Ciphertext, m.Tag) : "",
                m.CreatedAt, m.EditedAt, m.DeletedAt,
                Unread: m.SenderId != me && (readAt is null || m.CreatedAt > readAt));
        }).ToList();

        return Ok(dtos);
    }

    // POST /api/messages/ack — cihaz mesajları kaydetti; herkes aldıysa mesaj sunucudan silinir
    [HttpPost("ack")]
    public async Task<IActionResult> Ack([FromBody] AckMessagesRequest req, CancellationToken ct)
    {
        var me = CurrentUserId;
        var device = CurrentDeviceId;
        var messageIds = await _db.MessageDeliveries
            .Where(d => d.UserId == me && req.Seqs.Contains(d.Seq) &&
                        (device == null || d.DeviceId == null || d.DeviceId == device))
            .Select(d => d.MessageId)
            .ToListAsync(ct);
        if (messageIds.Count == 0) return NoContent();

        await _db.MessageDeliveries
            .Where(d => d.UserId == me && req.Seqs.Contains(d.Seq) &&
                        (device == null || d.DeviceId == null || d.DeviceId == device))
            .ExecuteDeleteAsync(ct);
        await _db.Messages
            .Where(m => messageIds.Contains(m.Id) && !_db.MessageDeliveries.Any(d => d.MessageId == m.Id))
            .ExecuteDeleteAsync(ct);
        await _photos.DropDeliveredAsync(_db, messageIds, ct);
        return NoContent();
    }

    // POST /api/messages/{conversationId}
    [HttpPost("{conversationId:guid}")]
    [EnableRateLimiting("message-send")]
    public async Task<IActionResult> Send(
        Guid conversationId,
        [FromBody] SendMessageRequest req,
        CancellationToken ct)
    {
        var me = CurrentUserId;
        if (await _conversations.GetActiveMemberAsync(conversationId, me, ct) is null)
            return Forbid();
        if (await RejectionAsync(conversationId, req.Content, ct) is { } reason)
            return BadRequest(new { error = reason });

        if (req.Id is { } wanted)
        {
            var taken = await _db.Messages.AsNoTracking().FirstOrDefaultAsync(m => m.Id == wanted, ct);
            // Cevabı kaybolan gönderim yeniden denenebilir: aynı mesaj ikinci kez yazılmaz.
            if (taken is not null)
                return taken.SenderId == me && taken.ConversationId == conversationId && taken.DeletedAt is null
                    ? Ok(new MessageDto(taken.Id, conversationId, me, req.Content, taken.CreatedAt, taken.EditedAt, null))
                    : Conflict(new { error = "id_in_use" });
        }

        await using var tx = await _db.Database.BeginTransactionAsync(ct);
        if (await RefuseAsync(conversationId, req.Content, ct) is { } refused) return refused;
        var cipher = _crypto.Encrypt(req.Content);
        var msg = new Message
        {
            Id = req.Id ?? Guid.NewGuid(),
            ConversationId = conversationId,
            SenderId = me,
            Iv = cipher.Iv,
            Ciphertext = cipher.Ciphertext,
            Tag = cipher.Tag,
        };
        _db.Messages.Add(msg);
        await _conversations.QueueDeliveryAsync(msg.Id, conversationId, except: null, ct);
        await _db.SaveChangesAsync(ct);
        await tx.CommitAsync(ct);
        await _conversations.TouchActivityAsync(conversationId, ct);

        var dto = new MessageDto(msg.Id, conversationId, me, req.Content,
            msg.CreatedAt, null, null);

        await _hub.Clients.Groups(await _conversations.GetLiveGroupsAsync(conversationId, ct)).SendAsync("MessageReceived", dto, ct);

        // FCM signal — offline cihazları uyandır (sender hariç)
        var memberIds = await _conversations.GetMemberIdsAsync(conversationId, ct);
        var focusing = await _pomodoro.FocusingAsync(conversationId, ct);
        foreach (var memberId in memberIds.Where(id => id != me))
        {
            if (focusing.Contains(memberId))
            {
                _pulse.Hold(conversationId, memberId);
                continue;
            }
            await _push.SendNewMessageSignalAsync(memberId, me, conversationId, ct);
        }

        return Created($"/api/messages/{msg.Id}", dto);
    }

    // PATCH /api/messages/{id}
    [HttpPatch("{id:guid}")]
    [EnableRateLimiting("message-send")]
    public async Task<IActionResult> Edit(Guid id, [FromBody] EditMessageRequest req, CancellationToken ct)
    {
        var me = CurrentUserId;
        var now = DateTime.UtcNow;
        var cipher = _crypto.Encrypt(req.Content);
        var msg = await _db.Messages.FirstOrDefaultAsync(m => m.Id == id, ct);
        if (msg is not null)
        {
            if (msg.DeletedAt is not null) return NotFound();
            if (msg.SenderId != me) return Forbid();
            // Gruptan çıkarılan, henüz teslim edilmemiş mesajıyla gruba yeni söz sokamaz.
            if (await _conversations.GetActiveMemberAsync(msg.ConversationId, me, ct) is null) return Forbid();
        }
        else
        {
            // Mesaj teslim edilip silinmiş: düzenleme, aynı kimlikle yeni bir kayıt olarak iletilir.
            // Sahipliği alıcı cihaz kendi kaydındaki gönderenle karşılaştırır.
            if (req.ConversationId is not { } convId) return NotFound();
            if (await _conversations.GetActiveMemberAsync(convId, me, ct) is null) return Forbid();
            msg = new Message { Id = id, ConversationId = convId, SenderId = me, CreatedAt = now };
            _db.Messages.Add(msg);
        }

        if (await RejectionAsync(msg.ConversationId, req.Content, ct) is { } reason)
            return BadRequest(new { error = reason });
        await using var tx = await _db.Database.BeginTransactionAsync(ct);
        if (await RefuseAsync(msg.ConversationId, req.Content, ct) is { } refused) return refused;

        msg.Iv = cipher.Iv;
        msg.Ciphertext = cipher.Ciphertext;
        msg.Tag = cipher.Tag;
        msg.EditedAt = now;
        await _conversations.QueueDeliveryAsync(msg.Id, msg.ConversationId, except: Origin, ct);
        await _db.SaveChangesAsync(ct);
        await tx.CommitAsync(ct);

        var ev = new MessageEditedEvent(msg.Id, msg.ConversationId, req.Content, now, me);
        await _hub.Clients.Groups(await _conversations.GetLiveGroupsAsync(msg.ConversationId, ct)).SendAsync("MessageEdited", ev, ct);

        return NoContent();
    }

    // DELETE /api/messages/{id}?conversationId=... — silme, bekleyen cihazlara da iletilir
    [HttpDelete("{id:guid}")]
    [EnableRateLimiting("message-send")]
    public async Task<IActionResult> Delete(Guid id, [FromQuery] Guid? conversationId, CancellationToken ct)
    {
        var me = CurrentUserId;
        var now = DateTime.UtcNow;
        var msg = await _db.Messages.FirstOrDefaultAsync(m => m.Id == id, ct);
        if (msg is not null)
        {
            if (msg.DeletedAt is not null) return NotFound();
            if (msg.SenderId != me) return Forbid();
        }
        else
        {
            if (conversationId is not { } convId) return NotFound();
            if (await _conversations.GetActiveMemberAsync(convId, me, ct) is null) return Forbid();
            msg = new Message { Id = id, ConversationId = convId, SenderId = me, CreatedAt = now };
            _db.Messages.Add(msg);
        }

        // Silinen mesajın içeriği beklerken de tutulmaz.
        var empty = _crypto.Encrypt("");
        msg.Iv = empty.Iv;
        msg.Ciphertext = empty.Ciphertext;
        msg.Tag = empty.Tag;
        msg.DeletedAt = now;
        await _db.MessageDeliveries.Where(d => d.MessageId == id && d.UserId == me).ExecuteDeleteAsync(ct);
        await _conversations.QueueDeliveryAsync(msg.Id, msg.ConversationId, except: Origin, ct);
        await _db.SaveChangesAsync(ct);
        await _photos.DropAsync(_db, p => p.MessageId == id && p.UploaderId == me, ct);

        var ev = new MessageDeletedEvent(msg.Id, msg.ConversationId, now, me);
        await _hub.Clients.Groups(await _conversations.GetLiveGroupsAsync(msg.ConversationId, ct)).SendAsync("MessageDeleted", ev, ct);

        return NoContent();
    }
}
