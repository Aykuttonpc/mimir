using Microsoft.AspNetCore.SignalR;
using Mimir.Api.Contracts;
using Mimir.Api.Hubs;
using Mimir.Api.Services.Conversations;
using Mimir.Api.Services.Presence;

namespace Mimir.Api.Services.Calls;

/// <summary>
/// Grup araması ve birebir arama: ses ve görüntü herkesin arasında doğrudan akar, sunucu yalnızca kimin aramada olduğunu tutar
/// ve şifreli bağlantı kurma mesajlarını taşır. Kayıt tutulmaz.
/// Gönderimler `_calls` kilidi içinde başlar ve beklenmez: istemci listede olmayanın bağlantısını kestiği için
/// eski liste yenisinin ardından gitmemeli, takılan bir alıcı ya da veritabanı da ötekileri bekletmemelidir.
/// </summary>
public class GroupCallService(
    IHubContext<DmHub> hub, IServiceScopeFactory scopes, PresenceTracker presence, ILogger<GroupCallService> logger)
{
    /// <summary> Herkes herkese ses gönderir; daha fazlası telefonların yükleme hızını aşar. </summary>
    public const int MaxParticipants = 8;
    /// <summary> Kamera açan, görüntüsünü herkese ayrı ayrı gönderir. </summary>
    public const int MaxCameras = 4;
    private static readonly TimeSpan Lease = TimeSpan.FromSeconds(50);
    /// <summary> Kopan canlı bağlantı çoğunlukla bu sürede geri gelir; daha eski teklif işe yaramaz. </summary>
    private static readonly TimeSpan HoldFor = TimeSpan.FromSeconds(15);
    private const int MaxHeld = 32;
    private static readonly TimeSpan RingFor = TimeSpan.FromSeconds(45);
    private static readonly TimeSpan RememberEnded = TimeSpan.FromMinutes(5);
    private static readonly TimeSpan NoteEvery = TimeSpan.FromMinutes(1);

    private sealed record Entry(GroupCallParticipantDto Info, DateTime SeenAt, DateTime NotedAt = default);
    private readonly Dictionary<Guid, List<Entry>> _calls = [];
    private readonly Dictionary<Guid, List<(GroupCallSignalEvent Signal, DateTime At)>> _held = [];
    /// <summary> Süren ya da çalan birebir aramalar. </summary>
    private readonly Dictionary<Guid, DirectCall> _direct = [];
    /// <summary> Biten birebir aramanın oturumları: haberi kaçıran istemci yeniden katılıp arkadaşını bir daha çaldırmasın. </summary>
    private readonly Dictionary<Guid, DateTime> _ended = [];
    /// <summary> Gruba haber verilecek aramalar; değer, giren ya da çıkan olduğunu söyler. </summary>
    private readonly Dictionary<Guid, bool> _telling = [];

    public List<GroupCallParticipantDto> Participants(Guid conversation)
    {
        lock (_calls) return _calls.TryGetValue(conversation, out var list) ? list.ConvertAll(e => e.Info) : [];
    }

    /// <summary> Arama doluysa ya da oturum bittiyse null. `opened` ilk giren olunduğunu, birebirde karşıyı çaldırdığını bildirir. </summary>
    public (GroupCallStateDto? State, bool Opened) Join(Guid conversation, Guid user, string username, Guid session, Guid? friend = null)
    {
        lock (_calls)
        {
            if (_ended.ContainsKey(session)) return (null, false);
            if (!_calls.TryGetValue(conversation, out var list)) _calls[conversation] = list = [];
            // Başkasının oturum kimliğiyle girip ona giden sinyali üstüne çekmek olmaz.
            if (list.Exists(e => e.Info.SessionId == session && e.Info.UserId != user)) return (null, false);
            var opened = list.Count == 0;
            // Uygulaması kapanıp yeniden arayan, eski oturumunun süresi dolmadan da çaldırabilmeli.
            if (friend is not null) opened = !list.Exists(e => e.Info.UserId == friend || e.Info.SessionId == session);
            // Aynı kişi başka cihazdan girerse eskisinin yerini alır.
            list.RemoveAll(e => e.Info.UserId == user);
            if (list.Count >= MaxParticipants) return (null, false);
            list.Add(new Entry(new GroupCallParticipantDto(user, username, session, false, false, false), DateTime.UtcNow));
            if (friend is { } callee) Ring(conversation, user, username, callee, opened);
            return (Announce(conversation, peopleChanged: true), opened);
        }
    }

    /// <summary>
    /// Süreyi yeniler; kamera ve ekran burada istenir. Yer yoksa ötekiler işlenir, Refused dolar.
    /// Oturum artık aramada değilse State null; istemci yeniden katılmalıdır. Refused "replaced" ise katılmamalıdır:
    /// aynı kişi başka cihazdan girmiştir, cihazlar birbirini düşürüp dururdu.
    /// `Note` odadaki koltuğun da yenileneceğini söyler: her yenilemede yazmak katılmalarla veritabanı için yarışır.
    /// </summary>
    public (GroupCallStateDto? State, string? Refused, bool Note) Beat(Guid conversation, Guid user, Guid session, GroupCallBeatRequest req)
    {
        string? refused = null;
        lock (_calls)
        {
            if (!_calls.TryGetValue(conversation, out var list)) return (null, null, false);
            var i = list.FindIndex(e => e.Info.UserId == user && e.Info.SessionId == session);
            if (i < 0) return (null, list.Exists(e => e.Info.UserId == user) ? "replaced" : null, false);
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
            var now = DateTime.UtcNow;
            var note = now - list[i].NotedAt > NoteEvery;
            list[i] = new Entry(next, now, note ? now : list[i].NotedAt);
            return (next != old ? Announce(conversation) : new GroupCallStateDto(conversation, Participants(conversation)), refused, note);
        }
    }

    /// <summary> Bu oturumun birebir araması bitti; istemci yeniden katılmamalıdır. </summary>
    public bool HasEnded(Guid session)
    {
        lock (_calls) return _ended.ContainsKey(session);
    }

    /// <summary> Kişiyi şu anda arayanlar; bildirimle uyanan uygulama bunu sorar. </summary>
    public List<CallRingingEvent> RingingFor(Guid user)
    {
        lock (_calls) return _direct.Where(d => d.Value.Callee == user && !d.Value.Answered).Select(d => Ringing(d.Key, d.Value)).ToList();
    }

    /// <summary> Yalnızca aranan reddedebilir; açılmış arama reddedilmez, kapatılır. </summary>
    public void Decline(Guid conversation, Guid user)
    {
        lock (_calls)
            if (_direct.TryGetValue(conversation, out var call) && call.Callee == user && !call.Answered) End(conversation, "declined");
    }

    /// <summary> Arkadaşlığı biten iki kişinin aramasını kapatır. </summary>
    public void EndBetween(Guid a, Guid b)
    {
        lock (_calls)
            foreach (var (conversation, call) in _direct.ToList())
                if ((call.Caller == a && call.Callee == b) || (call.Caller == b && call.Callee == a)) End(conversation, "ended");
    }

    public void Leave(Guid conversation, Guid user, Guid session) =>
        Remove(conversation, e => e.Info.UserId == user && e.Info.SessionId == session);

    public void RemoveUser(Guid conversation, Guid user) =>
        Remove(conversation, e => e.Info.UserId == user);

    public void Sweep()
    {
        var limit = DateTime.UtcNow - Lease;
        List<Guid> stale;
        lock (_calls)
        {
            stale = _calls.Where(c => c.Value.Exists(e => e.SeenAt < limit)).Select(c => c.Key).ToList();
            foreach (var (user, signals) in _held.ToList())
                if (signals.TrueForAll(s => s.At < DateTime.UtcNow - HoldFor)) _held.Remove(user);
        }
        foreach (var conversation in stale) Remove(conversation, e => e.SeenAt < limit);
        lock (_calls)
        {
            var now = DateTime.UtcNow;
            foreach (var (conversation, call) in _direct.ToList())
                if (!call.Answered && call.StartedAt < now - RingFor) End(conversation, "missed");
            foreach (var (session, at) in _ended.ToList())
                if (at < now - RememberEnded) _ended.Remove(session);
        }
    }

    /// <summary> İki taraf da aramada değilse taşınmaz. Alıcının canlı bağlantısı kopuksa kısa süre bekletilir. </summary>
    public bool Signal(Guid conversation, Guid user, Guid session, Guid to, string payload)
    {
        var signal = new GroupCallSignalEvent(conversation, user, session, to, payload);
        Guid receiver;
        lock (_calls)
        {
            if (!InCall(conversation, session, user) || Find(conversation, to) is not { } target) return false;
            receiver = target.UserId;
            // Bekleyeni varsa yenisi de bekler, yoksa öne geçerdi.
            var waiting = _held.TryGetValue(receiver, out var signals);
            if (waiting || !presence.IsOnline(receiver))
            {
                if (!waiting) _held[receiver] = signals = [];
                if (signals!.Count >= MaxHeld) signals.RemoveAt(0);
                signals.Add((signal, DateTime.UtcNow));
                return true;
            }
        }
        Send([receiver], "GroupCallSignal", signal);
        return true;
    }

    /// <summary> Kullanıcı çevrimiçi sayıldıktan sonra çağrılır; araya giren sinyal ya bekler ya doğrudan gider. </summary>
    public void Deliver(Guid user)
    {
        lock (_calls)
        {
            if (!_held.Remove(user, out var signals)) return;
            foreach (var (signal, at) in signals)
                if (at > DateTime.UtcNow - HoldFor &&
                    InCall(signal.ConversationId, signal.ToSessionId, user) &&
                    InCall(signal.ConversationId, signal.FromSessionId, signal.FromUserId))
                    Send([user], "GroupCallSignal", signal);
        }
    }

    /// <summary> Yeniden başlatmada süren aramaları devretmek için. </summary>
    public OpenCalls Snapshot()
    {
        lock (_calls) return new(_calls.ToDictionary(c => c.Key, c => c.Value.ConvertAll(e => e.Info)), new(_direct));
    }

    public void Restore(OpenCalls open)
    {
        lock (_calls)
        {
            foreach (var (conversation, people) in open.Calls ?? [])
                _calls.TryAdd(conversation, people.ConvertAll(p => new Entry(p, DateTime.UtcNow)));
            foreach (var (conversation, call) in open.Direct ?? []) _direct.TryAdd(conversation, call);
        }
    }

    /// <summary> Kilit içinde çağrılır. Karşı taraf aramadaysa giren yanıtlamıştır, değilse çaldırır. </summary>
    private void Ring(Guid conversation, Guid user, string username, Guid friend, bool opened)
    {
        if (opened)
        {
            var call = _direct[conversation] = new DirectCall(user, username, friend, DateTime.UtcNow, false);
            Send([friend], "CallRinging", Ringing(conversation, call));
        }
        else if (_direct.TryGetValue(conversation, out var call) && call.Callee == user && !call.Answered)
        {
            _direct[conversation] = call with { Answered = true };
            Send([user], "CallSettled", new CallSettledEvent(conversation, "answered"));
        }
    }

    private static CallRingingEvent Ringing(Guid conversation, DirectCall call) =>
        new(conversation, call.Caller, call.CallerName, new DateTimeOffset(call.StartedAt, TimeSpan.Zero).ToUnixTimeMilliseconds());

    /// <summary> Kilit içinde çağrılır. Birebir arama tek kişiyle sürmez. Haber listeden önce gider ki istemci yeniden katılmasın. </summary>
    private void End(Guid conversation, string reason)
    {
        if (!_direct.Remove(conversation, out var call)) return;
        if (_calls.Remove(conversation, out var left))
            foreach (var entry in left) _ended[entry.Info.SessionId] = DateTime.UtcNow;
        Send([call.Caller, call.Callee], "CallSettled", new CallSettledEvent(conversation, reason));
        Announce(conversation);
    }

    private GroupCallParticipantDto? Find(Guid conversation, Guid session) =>
        _calls.GetValueOrDefault(conversation)?.Find(e => e.Info.SessionId == session)?.Info;

    private bool InCall(Guid conversation, Guid session, Guid user) => Find(conversation, session)?.UserId == user;

    private void Remove(Guid conversation, Predicate<Entry> which)
    {
        lock (_calls)
        {
            if (!_calls.TryGetValue(conversation, out var list)) return;
            var gone = list.FindAll(which);
            if (gone.Count == 0) return;
            list.RemoveAll(which);
            if (_direct.TryGetValue(conversation, out var direct))
            {
                foreach (var entry in gone) _ended[entry.Info.SessionId] = DateTime.UtcNow;
                End(conversation, direct.Answered ? "ended" : "cancelled");
                return;
            }
            if (list.Count == 0) _calls.Remove(conversation);
            Announce(conversation, peopleChanged: true);
        }
    }

    /// <summary> Kilit içinde çağrılır. Aramadakiler veritabanına bakılmadan, gruptaki ötekiler arkadan öğrenir. </summary>
    private GroupCallStateDto Announce(Guid conversation, bool peopleChanged = false)
    {
        var state = new GroupCallStateDto(conversation, Participants(conversation));
        Send(state.Participants.Select(p => p.UserId), "GroupCallChanged", state);
        // Birlikte girenler tek sorguda bildirilir; yoksa bu sorgular katılmalarla yarışır.
        var pending = _telling.TryGetValue(conversation, out var changed);
        _telling[conversation] = changed || peopleChanged;
        if (!pending) _ = Task.Run(() => TellMembersAsync(conversation));
        return state;
    }

    private async Task TellMembersAsync(Guid conversation)
    {
        List<Guid>? members = null;
        for (var attempt = 1; members is null && attempt <= 5; attempt++)
        {
            try
            {
                await using var scope = scopes.CreateAsyncScope();
                members = await scope.ServiceProvider.GetRequiredService<IConversationService>().GetMemberIdsAsync(conversation);
            }
            catch (Exception ex)
            {
                logger.LogWarning("Arama listesi gruba bildirilemedi: {Error}", ex.GetType().Name);
                await Task.Delay(TimeSpan.FromSeconds(attempt));
            }
        }
        lock (_calls)
        {
            _telling.Remove(conversation, out var peopleChanged);
            if (members is null) return;
            var state = new GroupCallStateDto(conversation, Participants(conversation));
            // Aramadakiler her değişikliği zaten aldı.
            Send(members.Except(state.Participants.Select(p => p.UserId)), "GroupCallChanged", state);
            // Oda ekranı kimin aramada olduğunu da gösterir.
            if (peopleChanged) Send(members, "PomodoroChanged", new PomodoroChangedEvent(conversation));
        }
    }

    private void Send(IEnumerable<Guid> users, string name, object body) =>
        _ = hub.Clients.Groups(users.Select(u => $"user-{u}").ToList()).SendAsync(name, body);
}

/// <summary> İki arkadaşın araması; yanıtlanana kadar aranan kişinin cihazları çalar. </summary>
public record DirectCall(Guid Caller, string CallerName, Guid Callee, DateTime StartedAt, bool Answered);

public record OpenCalls(Dictionary<Guid, List<GroupCallParticipantDto>>? Calls, Dictionary<Guid, DirectCall>? Direct);
