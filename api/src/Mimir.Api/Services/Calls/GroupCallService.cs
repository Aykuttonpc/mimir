using Microsoft.AspNetCore.SignalR;
using Mimir.Api.Contracts;
using Mimir.Api.Hubs;
using Mimir.Api.Services.Conversations;

namespace Mimir.Api.Services.Calls;

/// <summary>
/// Grup araması: ses ve görüntü herkesin arasında doğrudan akar, sunucu yalnızca kimin aramada olduğunu tutar
/// ve şifreli bağlantı kurma mesajlarını taşır. Kayıt tutulmaz.
/// </summary>
public class GroupCallService(IHubContext<DmHub> hub, IServiceScopeFactory scopes)
{
    /// <summary> Herkes herkese ses gönderir; daha fazlası telefonların yükleme hızını aşar. </summary>
    public const int MaxParticipants = 8;
    /// <summary> Kamera açan, görüntüsünü herkese ayrı ayrı gönderir. </summary>
    public const int MaxCameras = 4;
    private static readonly TimeSpan Lease = TimeSpan.FromSeconds(50);

    private sealed record Entry(GroupCallParticipantDto Info, DateTime SeenAt);
    private readonly Dictionary<Guid, List<Entry>> _calls = [];

    public List<GroupCallParticipantDto> Participants(Guid conversation)
    {
        lock (_calls) return _calls.TryGetValue(conversation, out var list) ? list.ConvertAll(e => e.Info) : [];
    }

    /// <summary> Arama doluysa null. `opened` ilk giren olunduğunu bildirir. </summary>
    public async Task<(GroupCallStateDto? State, bool Opened)> JoinAsync(Guid conversation, Guid user, string username, Guid session)
    {
        bool opened;
        lock (_calls)
        {
            if (!_calls.TryGetValue(conversation, out var list)) _calls[conversation] = list = [];
            // Başkasının oturum kimliğiyle girip ona giden sinyali üstüne çekmek olmaz.
            if (list.Exists(e => e.Info.SessionId == session && e.Info.UserId != user)) return (null, false);
            opened = list.Count == 0;
            // Aynı kişi başka cihazdan girerse eskisinin yerini alır.
            list.RemoveAll(e => e.Info.UserId == user);
            if (list.Count >= MaxParticipants) return (null, false);
            list.Add(new Entry(new GroupCallParticipantDto(user, username, session, false, false, false), DateTime.UtcNow));
        }
        return (await AnnounceAsync(conversation), opened);
    }

    /// <summary>
    /// Süreyi yeniler; kamera ve ekran burada istenir. Yer yoksa ötekiler işlenir, Refused dolar.
    /// Oturum artık aramada değilse State null; istemci yeniden katılmalıdır.
    /// </summary>
    public async Task<(GroupCallStateDto? State, string? Refused)> BeatAsync(Guid conversation, Guid user, Guid session, GroupCallBeatRequest req)
    {
        bool changed;
        string? refused = null;
        lock (_calls)
        {
            if (!_calls.TryGetValue(conversation, out var list)) return (null, null);
            var i = list.FindIndex(e => e.Info.UserId == user && e.Info.SessionId == session);
            if (i < 0) return (null, null);
            var old = list[i].Info;
            var next = old with { Muted = req.Muted, Camera = req.Camera, Screen = req.Screen };
            if (next.Screen && !old.Screen && list.Exists(e => e.Info.Screen))
            {
                refused = "screen_busy";
                next = next with { Screen = false };
            }
            if (next.Camera && !old.Camera && list.Count(e => e.Info.Camera) >= MaxCameras)
            {
                refused = "camera_full";
                next = next with { Camera = false };
            }
            changed = next != old;
            list[i] = new Entry(next, DateTime.UtcNow);
        }
        var state = changed ? await AnnounceAsync(conversation) : new GroupCallStateDto(conversation, Participants(conversation));
        return (state, refused);
    }

    public Task LeaveAsync(Guid conversation, Guid user, Guid session) =>
        RemoveAsync(conversation, e => e.Info.UserId == user && e.Info.SessionId == session);

    public Task RemoveUserAsync(Guid conversation, Guid user, CancellationToken ct = default) =>
        RemoveAsync(conversation, e => e.Info.UserId == user);

    public async Task SweepAsync(CancellationToken ct)
    {
        var limit = DateTime.UtcNow - Lease;
        List<Guid> stale;
        lock (_calls) stale = _calls.Where(c => c.Value.Exists(e => e.SeenAt < limit)).Select(c => c.Key).ToList();
        foreach (var conversation in stale) await RemoveAsync(conversation, e => e.SeenAt < limit);
    }

    /// <summary> İki taraf da aramada değilse taşınmaz. </summary>
    public async Task<bool> SignalAsync(Guid conversation, Guid user, Guid session, Guid to, string payload, CancellationToken ct)
    {
        Guid target;
        lock (_calls)
        {
            if (!_calls.TryGetValue(conversation, out var list)) return false;
            if (!list.Exists(e => e.Info.UserId == user && e.Info.SessionId == session)) return false;
            if (list.Find(e => e.Info.SessionId == to) is not { } entry) return false;
            target = entry.Info.UserId;
        }
        await hub.Clients.Group($"user-{target}")
            .SendAsync("GroupCallSignal", new GroupCallSignalEvent(conversation, user, session, to, payload), ct);
        return true;
    }

    private async Task RemoveAsync(Guid conversation, Predicate<Entry> which)
    {
        lock (_calls)
        {
            if (!_calls.TryGetValue(conversation, out var list) || list.RemoveAll(which) == 0) return;
            if (list.Count == 0) _calls.Remove(conversation);
        }
        await AnnounceAsync(conversation);
    }

    private async Task<GroupCallStateDto> AnnounceAsync(Guid conversation)
    {
        using var scope = scopes.CreateScope();
        var groups = await scope.ServiceProvider.GetRequiredService<IConversationService>().GetLiveGroupsAsync(conversation);
        var state = new GroupCallStateDto(conversation, Participants(conversation));
        await hub.Clients.Groups(groups).SendAsync("GroupCallChanged", state);
        return state;
    }
}
