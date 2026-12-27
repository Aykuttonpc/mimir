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
using Mimir.Api.Services.Calls;
using Mimir.Api.Services.Conversations;
using Mimir.Api.Services.Pomodoro;
using Mimir.Api.Services.Security;

namespace Mimir.Api.Controllers;

/// <summary>
/// Şifreli grupların anahtar paketleri, commit sırası ve davetleri (ADR-028). İçerik istemciler
/// arasında şifrelidir; sunucu sırayı, rolleri ve üyeliği uygular.
/// </summary>
[ApiController]
[Route("api/mls")]
[Authorize]
public class MlsController : ControllerBase
{
    private const int CommitPage = 50;

    private readonly MimirDbContext _db;
    private readonly GroupKeyService _keys;
    private readonly IConversationService _convs;
    private readonly IFriendshipChecker _friends;
    private readonly IHubContext<DmHub> _hub;
    private readonly PomodoroService _pomodoro;
    private readonly GroupCallService _calls;

    public MlsController(
        MimirDbContext db, GroupKeyService keys, IConversationService convs, IFriendshipChecker friends,
        IHubContext<DmHub> hub, PomodoroService pomodoro, GroupCallService calls)
    {
        _db = db;
        _keys = keys;
        _convs = convs;
        _friends = friends;
        _hub = hub;
        _pomodoro = pomodoro;
        _calls = calls;
    }

    private Guid CurrentUserId =>
        Guid.TryParse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub"), out var id)
            ? id : throw new InvalidOperationException("user_id_missing");

    private async Task<CryptoDevice?> CurrentDeviceAsync(CancellationToken ct)
    {
        var me = CurrentUserId;
        return Guid.TryParse(Request.Headers["X-Device-Id"].FirstOrDefault(), out var id)
            ? await _db.CryptoDevices.AsNoTracking().FirstOrDefaultAsync(d => d.Id == id && d.UserId == me, ct)
            : null;
    }

    private BadRequestObjectResult DeviceRequired() => BadRequest(new { error = "device_required" });

    // ────── anahtar paketleri ──────

    // POST /api/mls/key-packages — bu cihazın paketleri; bilinen kimlik atlanır, yedek yenisiyle değişir
    [HttpPost("key-packages")]
    [EnableRateLimiting("keys-write")]
    public async Task<IActionResult> UploadPackages([FromBody] UploadKeyPackagesRequest req, CancellationToken ct)
    {
        if (await CurrentDeviceAsync(ct) is not { } device) return DeviceRequired();
        if (req.Packages.Count(p => p.LastResort) > 1) return BadRequest(new { error = "invalid_packages" });

        var known = (await _db.MlsKeyPackages.Where(p => p.DeviceId == device.Id)
            .Select(p => p.PackageId).ToListAsync(ct)).ToHashSet();
        var single = await _db.MlsKeyPackages.CountAsync(p => p.DeviceId == device.Id && !p.LastResort, ct);
        var fresh = req.Packages.Where(p => known.Add(p.Id)).ToList();
        if (single + fresh.Count(p => !p.LastResort) > MlsLimits.MaxPackagesPerDevice)
            return BadRequest(new { error = "too_many_keys" });

        await using var tx = await _db.Database.BeginTransactionAsync(ct);
        if (fresh.Any(p => p.LastResort))
            await _db.MlsKeyPackages.Where(p => p.DeviceId == device.Id && p.LastResort).ExecuteDeleteAsync(ct);
        _db.MlsKeyPackages.AddRange(fresh.Select(p => new MlsKeyPackage
        {
            DeviceId = device.Id, PackageId = p.Id, Content = p.Content, LastResort = p.LastResort,
        }));
        await _db.SaveChangesAsync(ct);
        await tx.CommitAsync(ct);
        if (known.Count == fresh.Count) await AnnounceReadyAsync(device, ct);
        return Ok(await PackageCountAsync(device.Id, ct));
    }

    // Cihaz ilk kez eklenebilir oldu: onu bekleyen grupların açık istemcileri mesajı beklemeden eklesin.
    private async Task AnnounceReadyAsync(CryptoDevice device, CancellationToken ct)
    {
        var waiting = await _db.MlsGroups.AsNoTracking()
            .Where(g => g.Generation > 0 &&
                _db.ConversationMembers.Any(m =>
                    m.ConversationId == g.ConversationId && m.UserId == device.UserId && m.LeftAt == null) &&
                !_db.MlsMembers.Any(m => m.ConversationId == g.ConversationId && m.DeviceId == device.Id))
            .Select(g => g.ConversationId).ToListAsync(ct);
        foreach (var id in waiting)
            await _hub.Clients.Groups(await _convs.GetLiveGroupsAsync(id, ct))
                .SendAsync("GroupKeysChanged", new GroupKeysChangedEvent(id), ct);
    }

    // GET /api/mls/key-packages/count
    [HttpGet("key-packages/count")]
    public async Task<IActionResult> PackageCount(CancellationToken ct) =>
        await CurrentDeviceAsync(ct) is { } device ? Ok(await PackageCountAsync(device.Id, ct)) : DeviceRequired();

    private async Task<KeyPackageCountResponse> PackageCountAsync(Guid deviceId, CancellationToken ct) => new(
        await _db.MlsKeyPackages.CountAsync(p => p.DeviceId == deviceId && !p.LastResort, ct),
        await _db.MlsKeyPackages.AnyAsync(p => p.DeviceId == deviceId && p.LastResort, ct));

    // POST /api/mls/key-packages/claim — cihaz başına bir paket; paketi olmayan cihaz listede dönmez
    [HttpPost("key-packages/claim")]
    [EnableRateLimiting("keys-claim")]
    public async Task<IActionResult> ClaimPackages([FromBody] ClaimKeyPackagesRequest req, CancellationToken ct)
    {
        var me = CurrentUserId;
        var devices = await _db.CryptoDevices.AsNoTracking()
            .Where(d => req.Devices.Contains(d.Curve25519Key))
            // Anahtarlar yalnızca kendime, arkadaşlarıma ve ortak sohbet üyelerine açık.
            .Where(d => d.UserId == me ||
                _db.Friendships.Any(f => f.Status == FriendshipStatus.Accepted &&
                    ((f.RequesterId == me && f.AddresseeId == d.UserId) ||
                     (f.RequesterId == d.UserId && f.AddresseeId == me))) ||
                _db.ConversationMembers.Any(m => m.UserId == me && m.LeftAt == null &&
                    _db.ConversationMembers.Any(o => o.ConversationId == m.ConversationId &&
                                                     o.UserId == d.UserId && o.LeftAt == null)))
            .ToDictionaryAsync(d => d.Id, ct);
        var ids = devices.Keys.ToArray();

        // Silen alır: aynı tek kullanımlık paket eşzamanlı iki isteğe verilemez.
        var taken = await _db.MlsKeyPackages.FromSql($"""
            DELETE FROM mls_key_packages WHERE "Seq" IN (
                SELECT DISTINCT ON ("DeviceId") "Seq" FROM mls_key_packages
                WHERE "DeviceId" = ANY({ids}) AND NOT "LastResort"
                ORDER BY "DeviceId", "Seq")
            RETURNING *
            """).AsNoTracking().ToListAsync(ct);
        var empty = ids.Except(taken.Select(p => p.DeviceId)).ToArray();
        taken.AddRange(await _db.MlsKeyPackages.AsNoTracking()
            .Where(p => empty.Contains(p.DeviceId) && p.LastResort).ToListAsync(ct));

        return Ok(taken.Select(p => new ClaimedKeyPackageDto(
            devices[p.DeviceId].UserId, devices[p.DeviceId].Curve25519Key, p.Content, p.LastResort)));
    }

    // ────── durum ──────

    // GET /api/mls/groups — üyesi olduğum şifreli grupların sırası; eşitleme bununla başlar
    [HttpGet("groups")]
    public async Task<IActionResult> Groups(CancellationToken ct)
    {
        if (await CurrentDeviceAsync(ct) is not { } device) return DeviceRequired();
        var me = CurrentUserId;
        return Ok(await _db.MlsGroups.AsNoTracking()
            .Where(g => _db.ConversationMembers.Any(m =>
                m.ConversationId == g.ConversationId && m.UserId == me && m.LeftAt == null))
            .OrderBy(g => g.ConversationId)
            .Select(g => new MlsGroupDto(
                g.ConversationId, g.Generation, g.Epoch,
                _db.MlsMembers.Any(m => m.ConversationId == g.ConversationId && m.DeviceId == device.Id && !m.Rejoining),
                _db.MlsMembers.Any(m => m.ConversationId == g.ConversationId && (m.DeviceId == null ||
                    !_db.ConversationMembers.Any(c =>
                        c.ConversationId == g.ConversationId && c.UserId == m.UserId && c.LeftAt == null))),
                _db.CryptoDevices.Any(d => d.Signature != null &&
                    _db.ConversationMembers.Any(c =>
                        c.ConversationId == g.ConversationId && c.UserId == d.UserId && c.LeftAt == null) &&
                    _db.MlsKeyPackages.Any(p => p.DeviceId == d.Id) &&
                    !_db.MlsMembers.Any(m =>
                        m.ConversationId == g.ConversationId && m.DeviceId == d.Id && !m.Rejoining))))
            .ToListAsync(ct));
    }

    // GET /api/mls/{conversationId} — grubun durumu; şifresizse neyin beklendiği
    [HttpGet("{conversationId:guid}")]
    public async Task<IActionResult> State(Guid conversationId, CancellationToken ct)
    {
        var me = CurrentUserId;
        var member = await _convs.GetActiveMemberAsync(conversationId, me, ct);
        if (member is null) return Forbid();
        if (!await IsGroupAsync(conversationId, ct)) return BadRequest(new { error = "not_a_group" });
        var device = await CurrentDeviceAsync(ct);

        var group = await _db.MlsGroups.AsNoTracking()
            .FirstOrDefaultAsync(g => g.ConversationId == conversationId, ct);
        var members = await _convs.GetMemberIdsAsync(conversationId, ct);
        if (group is null)
        {
            var blockers = await BlockersAsync(members, ct);
            return Ok(new MlsStateDto(false, 0, 0, false, false, members, [], [], [], blockers.Count == 0, blockers, false));
        }

        var tree = await _db.MlsMembers.AsNoTracking().Where(m => m.ConversationId == conversationId).ToListAsync(ct);
        var present = tree.Select(m => m.Curve25519Key).ToHashSet();
        var missing = await _db.CryptoDevices.AsNoTracking()
            .Where(d => members.Contains(d.UserId) && d.Signature != null &&
                        _db.MlsKeyPackages.Any(p => p.DeviceId == d.Id))
            .Select(d => new MlsDeviceDto(d.UserId, d.Curve25519Key)).ToListAsync(ct);
        return Ok(new MlsStateDto(
            true, group.Generation, group.Epoch,
            Joined: device is not null && tree.Any(m => m.DeviceId == device.Id && !m.Rejoining),
            Stale: tree.Any(m => m.DeviceId is null || !members.Contains(m.UserId)),
            members,
            Rejoining: tree.Where(m => m.Rejoining && m.DeviceId is not null)
                .Select(m => new MlsDeviceDto(m.UserId, m.Curve25519Key)).ToList(),
            Missing: missing.Where(d => !present.Contains(d.Curve25519)).ToList(),
            Gone: tree.Where(m => m.DeviceId is null || !members.Contains(m.UserId))
                .Select(m => new MlsDeviceDto(m.UserId, m.Curve25519Key)).ToList(),
            Ready: true, Blockers: [],
            CanReset: member.Role != ConversationMemberRole.Member ||
                group.Generation > 0 && !await _keys.Live(conversationId).AnyAsync(ct),
            FromStart: await _db.Conversations.AnyAsync(
                c => c.Id == conversationId && group.CreatedAt <= c.CreatedAt, ct)));
    }

    // Bütün üyelerin bütün cihazları paket yüklemeden grup çevrilmez: çevrilseydi eski sürüm okuyamazdı.
    private async Task<List<MlsBlockerDto>> BlockersAsync(List<Guid> members, CancellationToken ct)
    {
        var users = await _db.Users.AsNoTracking().Where(u => members.Contains(u.Id))
            .Select(u => new
            {
                u.Id, u.Username,
                Devices = _db.CryptoDevices.Where(d => d.UserId == u.Id).Select(d => new
                {
                    d.Label,
                    Ready = d.Signature != null && _db.MlsKeyPackages.Any(p => p.DeviceId == d.Id),
                }).ToList(),
            }).ToListAsync(ct);
        return users.SelectMany(u => u.Devices.Count == 0
                ? [new MlsBlockerDto(u.Id, u.Username, null)]
                : u.Devices.Where(d => !d.Ready).Select(d => new MlsBlockerDto(u.Id, u.Username, d.Label)))
            .ToList();
    }

    private Task<bool> IsGroupAsync(Guid conversationId, CancellationToken ct) =>
        _db.Conversations.AnyAsync(c => c.Id == conversationId && c.Type == ConversationType.Group, ct);

    // ────── commit ──────

    // POST /api/mls/{conversationId}/commits — dönemin tek kazananı; üyelik satırları aynı işlemde değişir
    [HttpPost("{conversationId:guid}/commits")]
    [EnableRateLimiting("mls-write")]
    [RequestSizeLimit(4_000_000)]
    public async Task<IActionResult> Submit(
        Guid conversationId, [FromBody] SubmitCommitRequest req, CancellationToken ct)
    {
        var me = CurrentUserId;
        if (await CurrentDeviceAsync(ct) is not { } device) return DeviceRequired();
        if (!await IsGroupAsync(conversationId, ct)) return Forbid();
        var added = (req.Added ?? []).ToHashSet();
        var removed = (req.Removed ?? []).ToHashSet();
        var addedUsers = (req.AddedUsers ?? []).ToHashSet();
        var removedUsers = (req.RemovedUsers ?? []).ToHashSet();

        await using var tx = await _db.Database.BeginTransactionAsync(ct);
        await _keys.LockAsync(conversationId, ct);

        // Cevabı kaybolan gönderim yinelenebilir; bu arada gruptan çıkmış olsa da sonucu öğrenir.
        var same = await _db.MlsCommits.AsNoTracking().FirstOrDefaultAsync(c => c.Id == req.Id, ct);
        if (same is not null)
            return same.ConversationId == conversationId && same.SenderCurve25519 == device.Curve25519Key
                ? Ok(new CommitAcceptedDto(same.Generation, same.Epoch + 1))
                : Conflict(new { error = "id_in_use" });

        var actor = await _convs.GetActiveMemberAsync(conversationId, me, ct);
        if (actor is null) return Forbid();
        var admin = actor.Role != ConversationMemberRole.Member;

        var group = await _db.MlsGroups.FirstOrDefaultAsync(g => g.ConversationId == conversationId, ct);
        var tree = await _db.MlsMembers.Where(m => m.ConversationId == conversationId).ToListAsync(ct);
        var founding = req.Epoch == 0 && req.Generation == (group?.Generation ?? 0) + 1;
        if (!founding && (group is null || req.Generation != group.Generation || req.Epoch != group.Epoch))
            return Conflict(new { error = "stale_epoch", generation = group?.Generation ?? 0, epoch = group?.Epoch ?? 0 });

        var members = await _db.ConversationMembers.Where(m => m.ConversationId == conversationId).ToListAsync(ct);
        var active = members.Where(m => m.LeftAt is null).Select(m => m.UserId).ToHashSet();

        if (founding)
        {
            if (addedUsers.Count + removedUsers.Count + removed.Count > 0)
                return BadRequest(new { error = "invalid_commit" });
            var alive = await _keys.Live(conversationId).AnyAsync(ct);
            if (!admin && (group is null || group.Generation == 0 || alive)) return Forbid();
            if (group is null)
            {
                var blockers = await BlockersAsync([.. active], ct);
                if (blockers.Count > 0) return Conflict(new { error = "group_not_ready", blockers });
                var all = await _db.CryptoDevices.Where(d => active.Contains(d.UserId))
                    .Select(d => d.Curve25519Key).ToListAsync(ct);
                if (!all.ToHashSet().SetEquals(added.Append(device.Curve25519Key)))
                    return Conflict(new { error = "device_list_changed" });
            }
            tree = [];
        }
        else if (!tree.Any(m => m.DeviceId == device.Id && !m.Rejoining))
        {
            return Conflict(new { error = "not_in_group", generation = group!.Generation, epoch = group.Epoch });
        }

        // ── kişiler ──
        if ((addedUsers.Count > 0 || removedUsers.Count > 0) && !admin) return Forbid();
        if (addedUsers.Overlaps(removedUsers) || !removedUsers.IsSubsetOf(active) || removedUsers.Contains(me))
            return BadRequest(new { error = "invalid_commit" });
        if (members.Any(m => removedUsers.Contains(m.UserId) && m.Role == ConversationMemberRole.Owner))
            return BadRequest(new { error = "owner_cannot_leave_or_be_removed" });
        foreach (var user in addedUsers)
        {
            if (active.Contains(user)) return Conflict(new { error = "already_member" });
            if (!await _friends.AreAcceptedAsync(me, user, ct)) return BadRequest(new { error = "not_friends", userId = user });
        }
        active.ExceptWith(removedUsers);
        active.UnionWith(addedUsers);
        if (active.Count > MlsLimits.MaxMembers) return BadRequest(new { error = "group_full", max = MlsLimits.MaxMembers });

        // ── cihazlar ──
        var leaving = tree.Where(m => removed.Contains(m.Curve25519Key)).ToList();
        if (removed.Contains(device.Curve25519Key)) return BadRequest(new { error = "invalid_commit" });
        if (tree.Any(m => removedUsers.Contains(m.UserId) && !removed.Contains(m.Curve25519Key)))
            return BadRequest(new { error = "device_left_behind" });
        // Yönetici olmayan, başkasının sağlam cihazını düşüremez.
        if (!admin && leaving.Any(m => m.UserId != me && m.DeviceId is not null && !m.Rejoining && active.Contains(m.UserId)))
            return Forbid();
        var staying = tree.Except(leaving).Select(m => m.Curve25519Key).ToHashSet();
        var devices = await _db.CryptoDevices.AsNoTracking().Where(d => added.Contains(d.Curve25519Key)).ToListAsync(ct);
        if (devices.Count != added.Count) return Conflict(new { error = "device_list_changed" });
        if (added.Contains(device.Curve25519Key) || added.Overlaps(staying) || devices.Any(d => !active.Contains(d.UserId)))
            return BadRequest(new { error = "invalid_commit" });
        if (addedUsers.Any(u => devices.All(d => d.UserId != u))) return BadRequest(new { error = "user_without_device" });
        if (added.Count > 0 && string.IsNullOrEmpty(req.Welcome)) return BadRequest(new { error = "welcome_required" });

        // ── kayıt ──
        if (founding)
        {
            await _db.MlsMembers.Where(m => m.ConversationId == conversationId).ExecuteDeleteAsync(ct);
            await _db.MlsCommits.Where(c => c.ConversationId == conversationId).ExecuteDeleteAsync(ct);
            await _db.MlsWelcomes.Where(w => w.ConversationId == conversationId).ExecuteDeleteAsync(ct);
            _db.ChangeTracker.Entries<MlsMember>().ToList().ForEach(e => e.State = EntityState.Detached);
            if (group is null) _db.MlsGroups.Add(group = new MlsGroup { ConversationId = conversationId });
            // Gönderen, yanıtı alıp `ack` ile bildirene kadar geride sayılır: yanıt kaybolursa
            // commit silinmemiş olmalı, yoksa kabul edildiğini öğrenemezdi.
            var founder = Leaf(device);
            founder.AckedEpoch = 0;
            _db.MlsMembers.Add(founder);
        }
        group!.Generation = req.Generation;
        group.Epoch = req.Epoch + 1;
        _db.MlsMembers.RemoveRange(leaving);
        // Yeniden eklenen cihazın satırı aynı anahtarı taşır; önce eskisi silinmeli.
        await _db.SaveChangesAsync(ct);

        foreach (var user in removedUsers)
            members.First(m => m.UserId == user).LeftAt = DateTime.UtcNow;
        foreach (var user in addedUsers)
        {
            var row = members.FirstOrDefault(m => m.UserId == user);
            if (row is null) _db.ConversationMembers.Add(row = new ConversationMember { ConversationId = conversationId, UserId = user });
            row.LeftAt = null;
            row.CanRunTimer = false;
            row.JoinedAt = DateTime.UtcNow;
            row.Role = ConversationMemberRole.Member;
        }
        _db.MlsCommits.Add(new MlsCommit
        {
            Id = req.Id, ConversationId = conversationId, Generation = req.Generation, Epoch = req.Epoch,
            SenderId = me, SenderCurve25519 = device.Curve25519Key, Content = req.Content,
        });
        var goneIds = leaving.Where(m => m.DeviceId is not null).Select(m => m.DeviceId!.Value).ToList();
        await _db.MlsWelcomeTargets
            .Where(t => goneIds.Contains(t.DeviceId) &&
                        _db.MlsWelcomes.Any(w => w.Id == t.WelcomeId && w.ConversationId == conversationId))
            .ExecuteDeleteAsync(ct);
        if (devices.Count > 0)
        {
            var welcome = new MlsWelcome
            {
                ConversationId = conversationId, Generation = group.Generation, Epoch = group.Epoch, Content = req.Welcome!,
            };
            _db.MlsWelcomes.Add(welcome);
            _db.MlsWelcomeTargets.AddRange(devices.Select(d => new MlsWelcomeTarget { WelcomeId = welcome.Id, DeviceId = d.Id }));
            _db.MlsMembers.AddRange(devices.Select(Leaf));
        }
        await _db.SaveChangesAsync(ct);
        await tx.CommitAsync(ct);

        await AnnounceAsync(conversationId, addedUsers, removedUsers, ct);
        return Ok(new CommitAcceptedDto(group.Generation, group.Epoch));

        MlsMember Leaf(CryptoDevice d) => new()
        {
            ConversationId = conversationId, Curve25519Key = d.Curve25519Key, UserId = d.UserId, DeviceId = d.Id,
            AckedEpoch = req.Epoch + 1,
        };
    }

    // Eski olaylar da gider: üye listesini gösteren ekranlar değişikliği bildikleri yoldan öğrenir.
    private async Task AnnounceAsync(
        Guid conversationId, HashSet<Guid> addedUsers, HashSet<Guid> removedUsers, CancellationToken ct)
    {
        foreach (var user in removedUsers)
        {
            await _pomodoro.LeaveAsync(conversationId, user, ct);
            _calls.RemoveUser(conversationId, user);
        }
        var live = await _convs.GetLiveGroupsAsync(conversationId, ct);
        var names = await _db.Users.AsNoTracking().Where(u => addedUsers.Contains(u.Id))
            .ToDictionaryAsync(u => u.Id, u => u.Username, ct);
        foreach (var (user, name) in names)
        {
            var member = new ConversationMemberDto(
                user, name, ConversationMemberRole.Member.ToString(), DateTime.UtcNow, null);
            await _hub.Clients.Groups(live)
                .SendAsync("ConversationMemberAdded", new ConversationMemberAddedEvent(conversationId, member), ct);
        }
        foreach (var user in removedUsers)
            await _hub.Clients.Groups([.. live, $"user-{user}"])
                .SendAsync("ConversationMemberRemoved", new ConversationMemberRemovedEvent(conversationId, user), ct);
        await _hub.Clients.Groups([.. live, .. removedUsers.Select(u => $"user-{u}")])
            .SendAsync("GroupKeysChanged", new GroupKeysChangedEvent(conversationId), ct);
    }

    // GET /api/mls/{conversationId}/commits?generation=&after= — `after` cihazın bulunduğu dönem
    [HttpGet("{conversationId:guid}/commits")]
    public async Task<IActionResult> Commits(
        Guid conversationId, [FromQuery] int generation, [FromQuery] long after, CancellationToken ct)
    {
        if (await CurrentDeviceAsync(ct) is not { } device) return DeviceRequired();
        if (!await _keys.Live(conversationId).AnyAsync(m => m.DeviceId == device.Id, ct)) return Forbid();
        return Ok(await _db.MlsCommits.AsNoTracking()
            .Where(c => c.ConversationId == conversationId && c.Generation == generation && c.Epoch >= after)
            .OrderBy(c => c.Epoch).Take(CommitPage)
            .Select(c => new MlsCommitDto(c.Id, c.Generation, c.Epoch, c.SenderId, c.Content, c.CreatedAt))
            .ToListAsync(ct));
    }

    // POST /api/mls/{conversationId}/ack — cihaz bu döneme geçti ve diske yazdı
    [HttpPost("{conversationId:guid}/ack")]
    public async Task<IActionResult> Ack(Guid conversationId, [FromBody] MlsAckRequest req, CancellationToken ct)
    {
        if (await CurrentDeviceAsync(ct) is not { } device) return DeviceRequired();
        await _db.MlsMembers
            .Where(m => m.ConversationId == conversationId && m.DeviceId == device.Id && m.AckedEpoch < req.Epoch &&
                        _db.MlsGroups.Any(g => g.ConversationId == conversationId &&
                                               g.Generation == req.Generation && g.Epoch >= req.Epoch))
            .ExecuteUpdateAsync(m => m.SetProperty(x => x.AckedEpoch, req.Epoch), ct);
        await _keys.PurgeCommitsAsync(conversationId, ct);
        return NoContent();
    }

    // ────── davet ──────

    // GET /api/mls/welcomes — bu cihazı bekleyen davetler
    [HttpGet("welcomes")]
    public async Task<IActionResult> Welcomes(CancellationToken ct)
    {
        if (await CurrentDeviceAsync(ct) is not { } device) return DeviceRequired();
        return Ok(await _db.MlsWelcomes.AsNoTracking()
            .Where(w => _db.MlsWelcomeTargets.Any(t => t.WelcomeId == w.Id && t.DeviceId == device.Id) &&
                        _db.MlsMembers.Any(m => m.ConversationId == w.ConversationId && m.DeviceId == device.Id) &&
                        _db.ConversationMembers.Any(m =>
                            m.ConversationId == w.ConversationId && m.UserId == device.UserId && m.LeftAt == null))
            .OrderBy(w => w.CreatedAt).Take(CommitPage)
            .Select(w => new MlsWelcomeDto(w.Id, w.ConversationId, w.Generation, w.Epoch, w.Content, w.CreatedAt))
            .ToListAsync(ct));
    }

    // DELETE /api/mls/welcomes/{id} — davet işlendi ya da işe yaramadı
    [HttpDelete("welcomes/{id:guid}")]
    public async Task<IActionResult> DropWelcome(Guid id, CancellationToken ct)
    {
        if (await CurrentDeviceAsync(ct) is not { } device) return DeviceRequired();
        await _db.MlsWelcomeTargets.Where(t => t.WelcomeId == id && t.DeviceId == device.Id).ExecuteDeleteAsync(ct);
        await _db.MlsWelcomes.Where(w => w.Id == id && !_db.MlsWelcomeTargets.Any(t => t.WelcomeId == id))
            .ExecuteDeleteAsync(ct);
        return NoContent();
    }

    // POST /api/mls/{conversationId}/rejoin — cihaz grubu sürdüremiyor; bir üye onu yeniden eklesin
    [HttpPost("{conversationId:guid}/rejoin")]
    [EnableRateLimiting("mls-write")]
    public async Task<IActionResult> Rejoin(Guid conversationId, CancellationToken ct)
    {
        if (await CurrentDeviceAsync(ct) is not { } device) return DeviceRequired();
        if (await _convs.GetActiveMemberAsync(conversationId, CurrentUserId, ct) is null) return Forbid();
        await using var tx = await _db.Database.BeginTransactionAsync(ct);
        await _keys.LockAsync(conversationId, ct);
        await _db.MlsMembers.Where(m => m.ConversationId == conversationId && m.DeviceId == device.Id)
            .ExecuteUpdateAsync(m => m.SetProperty(x => x.Rejoining, true), ct);
        await _db.MlsWelcomeTargets
            .Where(t => t.DeviceId == device.Id &&
                        _db.MlsWelcomes.Any(w => w.Id == t.WelcomeId && w.ConversationId == conversationId))
            .ExecuteDeleteAsync(ct);
        await tx.CommitAsync(ct);
        await _hub.Clients.Groups(await _convs.GetLiveGroupsAsync(conversationId, ct))
            .SendAsync("GroupKeysChanged", new GroupKeysChangedEvent(conversationId), ct);
        return NoContent();
    }
}
