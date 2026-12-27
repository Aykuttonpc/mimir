using Microsoft.EntityFrameworkCore;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.Services.Conversations;

/// <summary>
/// Şifreli grupların sıra ve üyelik kuralları (ADR-028). Sunucu içeriği göremez; yalnızca
/// hangi dönemin geçerli olduğunu ve kimin ağaçta sayıldığını bilir.
/// </summary>
public class GroupKeyService
{
    private readonly MimirDbContext _db;
    public GroupKeyService(MimirDbContext db) => _db = db;

    /// <summary> Üyeliği ya da dönemi değiştiren işlem; işlem bitene kadar mesaj da kabul edilmez. </summary>
    public Task LockAsync(Guid conversationId, CancellationToken ct) =>
        _db.Database.ExecuteSqlAsync(
            $"""SELECT 1 FROM conversations WHERE "Id" = {conversationId} FOR UPDATE""", ct);

    /// <summary> Mesaj kabulü: birbirini beklemez, üyelik değişikliğini bekler. </summary>
    public Task LockForSendAsync(Guid conversationId, CancellationToken ct) =>
        _db.Database.ExecuteSqlAsync(
            $"""SELECT 1 FROM conversations WHERE "Id" = {conversationId} FOR SHARE""", ct);

    /// <summary> Ağaçta durup artık okuma hakkı olmayan cihazlar: silinmiş ya da kişisi ayrılmış. </summary>
    public IQueryable<MlsMember> Stale(Guid conversationId) =>
        _db.MlsMembers.Where(m => m.ConversationId == conversationId && (m.DeviceId == null ||
            !_db.ConversationMembers.Any(c =>
                c.ConversationId == conversationId && c.UserId == m.UserId && c.LeftAt == null)));

    public IQueryable<MlsMember> Live(Guid conversationId) =>
        _db.MlsMembers.Where(m => m.ConversationId == conversationId && m.DeviceId != null && !m.Rejoining &&
            _db.ConversationMembers.Any(c =>
                c.ConversationId == conversationId && c.UserId == m.UserId && c.LeftAt == null));

    /// <summary>
    /// Mesaj içeriğinin sohbetin şifreleme durumuna uyup uymadığı. `LockForSendAsync` ile aynı
    /// işlemde çağrılır; yoksa üye çıkarılırken eski anahtarla yazılmış mesaj araya girebilir.
    /// </summary>
    public async Task<MessageRefusal?> CheckAsync(
        Guid conversationId, Guid userId, Guid? deviceId, string content, CancellationToken ct)
    {
        var header = GroupEnvelope.Parse(content);
        var group = await _db.MlsGroups.AsNoTracking()
            .FirstOrDefaultAsync(g => g.ConversationId == conversationId, ct);
        if (group is null)
            return GroupEnvelope.IsGroup(content) ? new MessageRefusal("group_not_encrypted", Permanent: true) : null;
        if (header is null) return new MessageRefusal("encryption_required", Permanent: true);

        var refusal = (string error) => new MessageRefusal(error, false, group.Generation, group.Epoch);
        if (deviceId is null ||
            !await Live(conversationId).AnyAsync(m => m.DeviceId == deviceId && m.UserId == userId, ct))
            return refusal("not_in_group");
        if (header.Value.Generation != group.Generation || header.Value.Epoch != group.Epoch)
            return refusal("stale_epoch");
        // Ayrılanın anahtarı hâlâ geçerliyken yazılan mesajı o da çözebilirdi.
        return await Stale(conversationId).AnyAsync(ct) ? refusal("rekey_required") : null;
    }

    /// <summary> Grubun ağacındaki bütün cihazların geçtiği dönemlerin commit'leri silinir. </summary>
    public async Task PurgeCommitsAsync(Guid conversationId, CancellationToken ct)
    {
        var oldest = await Live(conversationId).MinAsync(m => (long?)m.AckedEpoch, ct);
        if (oldest is not { } epoch) return;
        await _db.MlsCommits
            .Where(c => c.ConversationId == conversationId && c.Epoch < epoch &&
                        _db.MlsGroups.Any(g => g.ConversationId == conversationId && g.Generation == c.Generation))
            .ExecuteDeleteAsync(ct);
    }
}

/// <summary> `Permanent` değilse istemci eşitleyip yeniden şifreleyerek tekrar dener. </summary>
public record MessageRefusal(string Error, bool Permanent, int Generation = 0, long Epoch = 0);

/// <summary> `mimir-e2ee:g1:{kuşak}:{dönem}:{base64}` zarfının açıktaki başlığı. </summary>
public static class GroupEnvelope
{
    private const string Prefix = "mimir-e2ee:g1:";

    public static bool IsGroup(string content) => content.StartsWith(Prefix, StringComparison.Ordinal);

    public static (int Generation, long Epoch)? Parse(string content)
    {
        if (!IsGroup(content)) return null;
        var parts = content[Prefix.Length..].Split(':', 3);
        const System.Globalization.NumberStyles digits = System.Globalization.NumberStyles.None;
        return parts.Length == 3 && parts[2].Length > 0 &&
               int.TryParse(parts[0], digits, null, out var generation) &&
               long.TryParse(parts[1], digits, null, out var epoch)
            ? (generation, epoch)
            : null;
    }
}
