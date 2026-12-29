using System.Security.Cryptography;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Services.Calls;
using Mimir.Api.Services.Conversations;
using Mimir.Api.Services.Photos;

namespace Mimir.Api.Services.Security;

/// <summary>
/// Hesabı siler (ADR-036). Kullanıcı satırı adsız kalır: birebir sohbetin karşı tarafı ve grup
/// anahtarının üyelik kaydı ona başvurur.
/// </summary>
public sealed class AccountDeletion(
    MimirDbContext db,
    IPasswordHasher hasher,
    TokenGenerator tokens,
    DeviceSessions sessions,
    GroupMembership membership,
    GroupCallService calls,
    PhotoStore photos,
    ILogger<AccountDeletion> logger)
{
    /// <returns> Hata kodu; silindiyse null. </returns>
    public async Task<string?> DeleteAsync(Guid id, string password, CancellationToken ct)
    {
        var hash = await db.Users.Where(u => u.Id == id && u.Status != UserStatus.Deleted)
            .Select(u => u.PasswordHash).FirstOrDefaultAsync(ct);
        if (hash is null || !hasher.Verify(password, hash)) return "current_password_incorrect";
        if (await IsLastAdminAsync(id, ct)) return "last_admin";

        var friends = await db.Friendships.Where(f => f.RequesterId == id || f.AddresseeId == id)
            .Select(f => f.RequesterId == id ? f.AddresseeId : f.RequesterId).ToListAsync(ct);
        var groups = await (from m in db.ConversationMembers
                            join c in db.Conversations on m.ConversationId equals c.Id
                            where m.UserId == id && m.LeftAt == null && c.Type == ConversationType.Group
                            select c.Id).ToListAsync(ct);
        foreach (var group in groups) await membership.RemoveAsync(group, id, ct);
        db.ChangeTracker.Clear();

        Dictionary<Guid, string> closed;
        await using (var tx = await db.Database.BeginTransactionAsync(ct))
        {
            // Son iki yönetici aynı anda silinirse sunucu yöneticisiz kalırdı.
            await db.Database.ExecuteSqlAsync($"""SELECT 1 FROM users WHERE "IsAdmin" ORDER BY "Id" FOR UPDATE""", ct);
            if (await IsLastAdminAsync(id, ct)) return "last_admin";

            closed = await sessions.CloseAllAsync(id, "account_deleted", ct);
            await AnonymizeAsync(id, ct);
            await EraseAsync(id, ct);
            await tx.CommitAsync(ct);
        }

        foreach (var friend in friends) calls.EndBetween(id, friend);
        sessions.Drop(id, closed);
        logger.LogInformation("Account deleted: {UserId}", id);
        return null;
    }

    private async Task<bool> IsLastAdminAsync(Guid id, CancellationToken ct) =>
        await db.Users.AnyAsync(u => u.Id == id && u.IsAdmin, ct) &&
        !await db.Users.AnyAsync(u => u.Id != id && u.IsAdmin && u.Status == UserStatus.Active, ct);

    private Task AnonymizeAsync(Guid id, CancellationToken ct)
    {
        // Boşluk ve Türkçe harf kayıtta geçmediği için bu adı kimse alamaz.
        var name = "Silinmiş hesap " + Convert.ToHexString(RandomNumberGenerator.GetBytes(4)).ToLowerInvariant();
        var email = $"{id:N}@silindi.invalid";
        var hash = hasher.Hash(tokens.GenerateUrlSafeToken());
        return db.Users.Where(u => u.Id == id).ExecuteUpdateAsync(s => s
            .SetProperty(u => u.Username, name)
            .SetProperty(u => u.Email, email)
            .SetProperty(u => u.PasswordHash, hash)
            .SetProperty(u => u.Status, UserStatus.Deleted)
            .SetProperty(u => u.IsAdmin, false)
            .SetProperty(u => u.FriendKey, (string?)null)
            .SetProperty(u => u.ShareLastSeen, false)
            .SetProperty(u => u.ShareReadReceipts, false)
            .SetProperty(u => u.LastSeenAt, (DateTime?)null)
            .SetProperty(u => u.UpdatedAt, DateTime.UtcNow), ct);
    }

    // Kullanıcı satırı kaldığı için hiçbir yabancı anahtar bunları kendiliğinden silmez.
    private async Task EraseAsync(Guid id, CancellationToken ct)
    {
        await photos.DropAsync(db, p => p.UploaderId == id, ct);
        await db.Messages.Where(m => m.SenderId == id).ExecuteDeleteAsync(ct);
        await db.MessageDeliveries.Where(d => d.UserId == id).ExecuteDeleteAsync(ct);

        await db.UserAvatars.Where(a => a.UserId == id).ExecuteDeleteAsync(ct);
        await db.AvatarKeys.Where(k => k.OwnerId == id).ExecuteDeleteAsync(ct);
        await db.CryptoDevices.Where(d => d.UserId == id).ExecuteDeleteAsync(ct);
        await db.RemovedDevices.Where(d => d.UserId == id).ExecuteDeleteAsync(ct);
        await db.RefreshTokens.Where(t => t.UserId == id).ExecuteDeleteAsync(ct);
        await db.UserSessions.Where(s => s.UserId == id).ExecuteDeleteAsync(ct);
        await db.UserDeviceTokens.Where(t => t.UserId == id).ExecuteDeleteAsync(ct);

        await db.Friendships.Where(f => f.RequesterId == id || f.AddresseeId == id).ExecuteDeleteAsync(ct);
        await db.FriendCodes.Where(c => c.IssuerId == id || c.RedeemedByUserId == id).ExecuteDeleteAsync(ct);
        await db.OtpCodes.Where(o => o.UserId == id).ExecuteDeleteAsync(ct);
        await db.AdminApprovals.Where(a => a.UserId == id).ExecuteDeleteAsync(ct);
        await db.Invitations.Where(i => i.RedeemedByUserId == id).ExecuteDeleteAsync(ct);

        await db.PomodoroSeats.Where(x => x.UserId == id).ExecuteDeleteAsync(ct);
        await db.PomodoroFocus.Where(x => x.UserId == id).ExecuteDeleteAsync(ct);
        await db.PomodoroVisits.Where(x => x.UserId == id).ExecuteDeleteAsync(ct);
        await db.PomodoroSessionVotes.Where(x => x.UserId == id).ExecuteDeleteAsync(ct);
        await db.PomodoroLevels.Where(x => x.UserId == id).ExecuteDeleteAsync(ct);
        await db.PomodoroDays.Where(x => x.UserId == id).ExecuteDeleteAsync(ct);
        await db.PomodoroTasks.Where(x => x.UserId == id).ExecuteDeleteAsync(ct);
        await db.PomodoroLessons.Where(x => x.UserId == id).ExecuteDeleteAsync(ct);
        await db.PomodoroCards.Where(c => c.CreatedById == id)
            .ExecuteUpdateAsync(s => s.SetProperty(c => c.CreatedById, (Guid?)null), ct);
        await db.PomodoroCards.Where(c => c.AssigneeId == id)
            .ExecuteUpdateAsync(s => s.SetProperty(c => c.AssigneeId, (Guid?)null), ct);
    }
}
