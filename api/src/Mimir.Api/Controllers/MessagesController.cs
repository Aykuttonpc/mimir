using System.Security.Claims;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;
using Microsoft.AspNetCore.SignalR;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Hubs;
using Mimir.Api.Services.Conversations;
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
    private readonly IPushDispatcher _push;
    private readonly ILogger<MessagesController> _logger;

    public MessagesController(
        MimirDbContext db,
        IMessageCrypto crypto,
        IHubContext<DmHub> hub,
        IConversationService conversations,
        IPushDispatcher push,
        ILogger<MessagesController> logger)
    {
        _db = db;
        _crypto = crypto;
        _hub = hub;
        _conversations = conversations;
        _push = push;
        _logger = logger;
    }

    private Guid CurrentUserId =>
        Guid.TryParse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub"), out var id)
            ? id
            : throw new InvalidOperationException("user_id_missing");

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

    // GET /api/messages/pending — bu kullanıcıya teslim edilmeyi bekleyenler, kuyruk sırasıyla
    [HttpGet("pending")]
    public async Task<IActionResult> Pending([FromQuery] int limit = 200, CancellationToken ct = default)
    {
        var me = CurrentUserId;
        var rows = await (
            from d in _db.MessageDeliveries.AsNoTracking()
            join m in _db.Messages.AsNoTracking() on d.MessageId equals m.Id
            where d.UserId == me
            orderby d.Seq
            select new { d.Seq, Message = m }
        ).Take(Math.Clamp(limit, 1, 500)).ToListAsync(ct);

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
        var messageIds = await _db.MessageDeliveries
            .Where(d => d.UserId == me && req.Seqs.Contains(d.Seq))
            .Select(d => d.MessageId)
            .ToListAsync(ct);
        if (messageIds.Count == 0) return NoContent();

        await _db.MessageDeliveries
            .Where(d => d.UserId == me && req.Seqs.Contains(d.Seq))
            .ExecuteDeleteAsync(ct);
        await _db.Messages
            .Where(m => messageIds.Contains(m.Id) && !_db.MessageDeliveries.Any(d => d.MessageId == m.Id))
            .ExecuteDeleteAsync(ct);
        return NoContent();
    }

    // POST /api/messages/{conversationId}
    [HttpPost("{conversationId:guid}")]
    public async Task<IActionResult> Send(
        Guid conversationId,
        [FromBody] SendMessageRequest req,
        CancellationToken ct)
    {
        var me = CurrentUserId;
        if (await _conversations.GetActiveMemberAsync(conversationId, me, ct) is null)
            return Forbid();

        var cipher = _crypto.Encrypt(req.Content);
        var msg = new Message
        {
            ConversationId = conversationId,
            SenderId = me,
            Iv = cipher.Iv,
            Ciphertext = cipher.Ciphertext,
            Tag = cipher.Tag,
        };
        _db.Messages.Add(msg);
        await _conversations.QueueDeliveryAsync(msg.Id, conversationId, exceptUserId: null, ct);
        await _db.SaveChangesAsync(ct);
        await _conversations.TouchActivityAsync(conversationId, ct);

        var dto = new MessageDto(msg.Id, conversationId, me, req.Content,
            msg.CreatedAt, null, null);

        // SignalR broadcast — conv-{id} group'una tüm üye cihazları üye
        await _hub.Clients.Group($"conv-{conversationId}").SendAsync("MessageReceived", dto, ct);

        // FCM signal — offline cihazları uyandır (sender hariç)
        var memberIds = await _conversations.GetMemberIdsAsync(conversationId, ct);
        foreach (var memberId in memberIds.Where(id => id != me))
        {
            await _push.SendNewMessageSignalAsync(memberId, me, conversationId, ct);
        }

        return Created($"/api/messages/{msg.Id}", dto);
    }

    // PATCH /api/messages/{id}
    [HttpPatch("{id:guid}")]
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

        msg.Iv = cipher.Iv;
        msg.Ciphertext = cipher.Ciphertext;
        msg.Tag = cipher.Tag;
        msg.EditedAt = now;
        await _conversations.QueueDeliveryAsync(msg.Id, msg.ConversationId, exceptUserId: me, ct);
        await _db.SaveChangesAsync(ct);

        var ev = new MessageEditedEvent(msg.Id, msg.ConversationId, req.Content, now, me);
        await _hub.Clients.Group($"conv-{msg.ConversationId}").SendAsync("MessageEdited", ev, ct);

        return NoContent();
    }

    // DELETE /api/messages/{id}?conversationId=... — silme, bekleyen cihazlara da iletilir
    [HttpDelete("{id:guid}")]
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
        await _conversations.QueueDeliveryAsync(msg.Id, msg.ConversationId, exceptUserId: me, ct);
        await _db.SaveChangesAsync(ct);

        var ev = new MessageDeletedEvent(msg.Id, msg.ConversationId, now, me);
        await _hub.Clients.Group($"conv-{msg.ConversationId}").SendAsync("MessageDeleted", ev, ct);

        return NoContent();
    }
}
