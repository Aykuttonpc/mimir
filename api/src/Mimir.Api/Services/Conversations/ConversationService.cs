using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.Services.Conversations;

/// <summary>
/// Sprint #14: Conversation yardımcı servisi — membership, idempotent DM lookup,
/// authorize helper'ları. Controller + Hub aynı mantığı paylaşır.
/// </summary>
public interface IConversationService
{
    Task<ConversationMember?> GetActiveMemberAsync(Guid conversationId, Guid userId, CancellationToken ct = default);
    Task<Conversation?> FindDmAsync(Guid userA, Guid userB, CancellationToken ct = default);
    Task<List<Guid>> GetMemberIdsAsync(Guid conversationId, CancellationToken ct = default);
    Task TouchActivityAsync(Guid conversationId, CancellationToken ct = default);

    /// <summary>
    /// Mesajı etkin üyelerin her cihazının teslim kuyruğuna koyar (kaydetmek çağırana kalır). Eski
    /// kayıt yenisiyle değişir; böylece düzenleme ve silme de yeniden teslim edilir.
    /// `except` işlemi yapan cihazdır: değişikliği zaten bilir.
    /// </summary>
    Task QueueDeliveryAsync(Guid messageId, Guid conversationId, DeliveryOrigin? except, CancellationToken ct = default);

    /// <summary>
    /// Canlı olayın gideceği kişisel gruplar. Üyelik her yayında okunur: bağlantı anında kurulan bir
    /// sohbet grubu yeni sohbeti kaçırır, çıkarılan üyeye de olay göndermeyi sürdürürdü.
    /// </summary>
    async Task<List<string>> GetLiveGroupsAsync(Guid conversationId, CancellationToken ct = default)
        => (await GetMemberIdsAsync(conversationId, ct)).ConvertAll(id => $"user-{id}");
}

/// <summary> Değişikliği yapan üye; cihazını bildirmediyse üyenin hiçbir cihazına yeniden teslim edilmez. </summary>
public record DeliveryOrigin(Guid UserId, Guid? DeviceId);

public class ConversationService : IConversationService
{
    private readonly MimirDbContext _db;
    public ConversationService(MimirDbContext db) => _db = db;

    public Task<ConversationMember?> GetActiveMemberAsync(Guid conversationId, Guid userId, CancellationToken ct = default)
        => _db.ConversationMembers
            .FirstOrDefaultAsync(m =>
                m.ConversationId == conversationId &&
                m.UserId == userId &&
                m.LeftAt == null, ct);

    /// <summary>
    /// İki user arasında zaten DM Conversation varsa onu döner — idempotent createDm için.
    /// </summary>
    public async Task<Conversation?> FindDmAsync(Guid userA, Guid userB, CancellationToken ct = default)
    {
        var convIds = await _db.ConversationMembers
            .AsNoTracking()
            .Where(m => m.UserId == userA && m.LeftAt == null)
            .Select(m => m.ConversationId)
            .ToListAsync(ct);
        if (convIds.Count == 0) return null;

        return await _db.Conversations
            .AsNoTracking()
            .Where(c => c.Type == ConversationType.Dm && convIds.Contains(c.Id))
            .Where(c => _db.ConversationMembers.Any(m =>
                m.ConversationId == c.Id && m.UserId == userB && m.LeftAt == null))
            .FirstOrDefaultAsync(ct);
    }

    public Task<List<Guid>> GetMemberIdsAsync(Guid conversationId, CancellationToken ct = default)
        => _db.ConversationMembers
            .AsNoTracking()
            .Where(m => m.ConversationId == conversationId && m.LeftAt == null)
            .Select(m => m.UserId)
            .ToListAsync(ct);

    public async Task QueueDeliveryAsync(Guid messageId, Guid conversationId, DeliveryOrigin? except, CancellationToken ct = default)
    {
        var members = await GetMemberIdsAsync(conversationId, ct);
        var devices = await _db.CryptoDevices.AsNoTracking()
            .Where(d => members.Contains(d.UserId))
            .Select(d => new { d.UserId, d.Id })
            .ToListAsync(ct);

        // Şifreli grupta yalnızca ağaçtaki cihazlar çözebilir; ötekilere okunamaz mesaj gitmesin.
        if (await _db.MlsGroups.AnyAsync(g => g.ConversationId == conversationId, ct))
        {
            var inTree = await _db.MlsMembers.AsNoTracking()
                .Where(m => m.ConversationId == conversationId && m.DeviceId != null && !m.Rejoining)
                .Select(m => m.DeviceId!.Value).ToListAsync(ct);
            devices = devices.Where(d => inTree.Contains(d.Id)).ToList();
            members = members.Where(u => devices.Any(d => d.UserId == u)).ToList();
        }

        var targets = members
            .SelectMany(userId => devices.Where(d => d.UserId == userId).Select(d => (Guid?)d.Id)
                .DefaultIfEmpty(null)
                .Select(deviceId => (UserId: userId, DeviceId: deviceId)))
            .Where(t => except is null || t.UserId != except.UserId ||
                        (except.DeviceId is not null && t.DeviceId is not null && t.DeviceId != except.DeviceId))
            .ToList();

        var targetUsers = targets.Select(t => t.UserId).Distinct().ToList();
        var origin = except?.UserId;
        var originDevice = except?.DeviceId;
        await _db.MessageDeliveries
            .Where(d => d.MessageId == messageId && targetUsers.Contains(d.UserId) &&
                        (d.UserId != origin || d.DeviceId != originDevice))
            .ExecuteDeleteAsync(ct);
        foreach (var (userId, deviceId) in targets)
            _db.MessageDeliveries.Add(new MessageDelivery { MessageId = messageId, UserId = userId, DeviceId = deviceId });
    }

    public Task TouchActivityAsync(Guid conversationId, CancellationToken ct = default)
        => _db.Conversations
            .Where(c => c.Id == conversationId)
            .ExecuteUpdateAsync(c => c.SetProperty(x => x.LastActivityAt, DateTime.UtcNow), ct);
}
