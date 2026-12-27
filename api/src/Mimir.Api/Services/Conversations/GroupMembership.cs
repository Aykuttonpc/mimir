using Microsoft.AspNetCore.SignalR;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Hubs;
using Mimir.Api.Services.Calls;
using Mimir.Api.Services.Photos;
using Mimir.Api.Services.Pomodoro;

namespace Mimir.Api.Services.Conversations;

/// <summary> Gruptan ayrılma ve grubu silme; aramayı, odayı ve açık istemcileri de günceller. </summary>
public sealed class GroupMembership(
    MimirDbContext db,
    IConversationService convs,
    GroupKeyService groupKeys,
    IHubContext<DmHub> hub,
    PomodoroService pomodoro,
    GroupCallService calls,
    PhotoStore photos)
{
    /// <summary> Son üye ayrılırsa grup silinir. </summary>
    public async Task RemoveAsync(Guid id, Guid userId, CancellationToken ct)
    {
        if (!await LeaveAsync(id, userId, ct))
        {
            await DeleteAsync(id, ct);
            return;
        }

        // Önce arama: odadan ayrılma bildirimleri sürerken çıkarılan kişi dinlemeyi sürdürmesin.
        calls.RemoveUser(id, userId);
        await pomodoro.LeaveAsync(id, userId, ct);

        // Çıkarılan kişi artık üye değildir ama bunu öğrenmesi gerekir.
        await hub.Clients.Groups([.. await convs.GetLiveGroupsAsync(id, ct), $"user-{userId}"])
            .SendAsync("ConversationMemberRemoved", new ConversationMemberRemovedEvent(id, userId), ct);
    }

    /// <summary>
    /// Üyeyi gruptan ayırır; ayrılan sahipse sahiplik önce yöneticiye, yoksa en eski üyeye geçer.
    /// Geriye kimse kalmayacaksa bir şey yapmaz ve false döner.
    /// </summary>
    private async Task<bool> LeaveAsync(Guid id, Guid userId, CancellationToken ct)
    {
        await using var tx = await db.Database.BeginTransactionAsync(ct);
        await groupKeys.LockAsync(id, ct);
        // Kilit beklenirken roller değişmiş olabilir.
        db.ChangeTracker.Clear();
        var members = await db.ConversationMembers
            .Where(m => m.ConversationId == id && m.LeftAt == null).ToListAsync(ct);
        if (members.Find(m => m.UserId == userId) is not { } leaving) return true;

        var others = members.Where(m => m.UserId != userId).ToList();
        if (others.Count == 0) return false;
        if (leaving.Role == ConversationMemberRole.Owner)
        {
            var heir = others.OrderBy(m => m.Role == ConversationMemberRole.Admin ? 0 : 1).ThenBy(m => m.JoinedAt).First();
            heir.Role = ConversationMemberRole.Owner;
            leaving.Role = ConversationMemberRole.Member;
        }
        leaving.LeftAt = DateTime.UtcNow;
        await db.SaveChangesAsync(ct);
        await tx.CommitAsync(ct);
        return true;
    }

    public async Task DeleteAsync(Guid id, CancellationToken ct)
    {
        // Odadakiler önce kaldırılır: odaktayken susturulmuş telefonlar öyle kalmasın.
        var seated = await db.PomodoroSeats.Where(s => s.ConversationId == id).Select(s => s.UserId).ToListAsync(ct);
        foreach (var user in seated) await pomodoro.LeaveAsync(id, user, ct);

        List<Guid> members;
        await using (var tx = await db.Database.BeginTransactionAsync(ct))
        {
            await groupKeys.LockAsync(id, ct);
            members = await convs.GetMemberIdsAsync(id, ct);
            await photos.DropAsync(db, p => p.ConversationId == id, ct);
            // Mesaj ve üyelik tablolarının sohbete yabancı anahtarı yok; elle silinir.
            await db.Messages.Where(m => m.ConversationId == id).ExecuteDeleteAsync(ct);
            await db.ConversationMembers.Where(m => m.ConversationId == id).ExecuteDeleteAsync(ct);
            await db.Conversations.Where(c => c.Id == id).ExecuteDeleteAsync(ct);
            await tx.CommitAsync(ct);
        }

        foreach (var user in members)
        {
            calls.RemoveUser(id, user);
            // Yayındaki istemciler "gruptan çıkarıldın" olayını tanır; ayrı bir silme olayını tanımazdı.
            await hub.Clients.Group($"user-{user}")
                .SendAsync("ConversationMemberRemoved", new ConversationMemberRemovedEvent(id, user), CancellationToken.None);
        }
    }
}
