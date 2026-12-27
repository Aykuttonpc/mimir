using System.Security.Claims;
using System.Threading.RateLimiting;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.SignalR;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Services.Calls;
using Mimir.Api.Services.Conversations;
using Mimir.Api.Services.Presence;
using Mimir.Api.Services.Push;
using Mimir.Api.Services.Security;

namespace Mimir.Api.Hubs;

/// <summary>
/// Her bağlantı yalnızca `user-{id}` grubuna girer; sohbet olayları güncel üyelerin gruplarına yayınlanır.
/// Sesli arama yalnızca birebir sohbettedir.
/// </summary>
[Authorize]
public class DmHub : Hub
{
    private readonly MimirDbContext _db;
    private readonly IConversationService _convs;
    private readonly IFriendshipChecker _friends;
    private readonly PresenceTracker _presence;
    private readonly IPushDispatcher _push;
    private readonly PendingCallStore _calls;
    private readonly GroupCallService _groupCalls;
    private readonly SessionGate _gate;
    private readonly ILogger<DmHub> _logger;
    private static readonly PartitionedRateLimiter<Guid> Offers = PartitionedRateLimiter.Create<Guid, Guid>(user =>
        RateLimitPartition.GetFixedWindowLimiter(user, _ => new FixedWindowRateLimiterOptions
        {
            PermitLimit = 30, Window = TimeSpan.FromMinutes(1),
        }));

    public DmHub(
        MimirDbContext db,
        IConversationService convs,
        IFriendshipChecker friends,
        PresenceTracker presence,
        IPushDispatcher push,
        PendingCallStore calls,
        GroupCallService groupCalls,
        SessionGate gate,
        ILogger<DmHub> logger)
    {
        _db = db;
        _convs = convs;
        _friends = friends;
        _presence = presence;
        _push = push;
        _calls = calls;
        _groupCalls = groupCalls;
        _gate = gate;
        _logger = logger;
    }

    private Guid CurrentUserId =>
        Guid.TryParse(
            Context.User?.FindFirstValue(ClaimTypes.NameIdentifier) ?? Context.User?.FindFirstValue("sub"),
            out var id)
            ? id
            : throw new HubException("user_id_missing");

    public override async Task OnConnectedAsync()
    {
        var userId = CurrentUserId;
        // Önce kaydedilir, sonra sorulur: tam bu sırada kaldırılan cihaz arada kaçamaz.
        _gate.Track(userId, Context);
        if (SessionGate.SessionOf(Context.User) is { } session &&
            await _gate.ClosedReasonAsync(_db, session, Context.ConnectionAborted) is { } reason)
        {
            _gate.Untrack(Context.ConnectionId);
            throw new HubException(reason);
        }
        await Groups.AddToGroupAsync(Context.ConnectionId, $"user-{userId}");

        var transitioned = _presence.TrackConnect(userId);
        try
        {
            await WelcomeAsync(userId, transitioned);
        }
        catch
        {
            // Bağlantı kurulamazsa kapanış olayı gelmez; kişi hep çevrimiçi görünür kalmasın.
            _presence.TrackDisconnect(userId);
            _gate.Untrack(Context.ConnectionId);
            throw;
        }
    }

    private async Task WelcomeAsync(Guid userId, bool transitioned)
    {
        _groupCalls.Deliver(userId);
        _logger.LogDebug("DM Hub connected: user={UserId} conn={ConnId} firstConn={First}",
            userId, Context.ConnectionId, transitioned);
        if (transitioned && await SharesLastSeenAsync(userId))
        {
            await BroadcastPresenceToFriendsAsync(userId, online: true, lastSeenAt: null);
        }
        await base.OnConnectedAsync();
    }

    public override async Task OnDisconnectedAsync(Exception? exception)
    {
        var userId = CurrentUserId;
        _gate.Untrack(Context.ConnectionId);
        await Groups.RemoveFromGroupAsync(Context.ConnectionId, $"user-{userId}");

        var transitioned = _presence.TrackDisconnect(userId);
        if (transitioned && await SharesLastSeenAsync(userId))
        {
            var now = DateTime.UtcNow;
            await _db.Users
                .Where(u => u.Id == userId)
                .ExecuteUpdateAsync(u => u.SetProperty(x => x.LastSeenAt, now));
            await BroadcastPresenceToFriendsAsync(userId, online: false, lastSeenAt: now);
        }
        await base.OnDisconnectedAsync(exception);
    }

    private Task<bool> SharesLastSeenAsync(Guid userId) =>
        _db.Users.AsNoTracking().Where(u => u.Id == userId).Select(u => u.ShareLastSeen).FirstOrDefaultAsync();

    private async Task BroadcastPresenceToFriendsAsync(Guid userId, bool online, DateTime? lastSeenAt)
    {
        var friendIds = await _db.Friendships
            .AsNoTracking()
            .Where(f => f.Status == FriendshipStatus.Accepted &&
                        (f.RequesterId == userId || f.AddresseeId == userId))
            .Select(f => f.RequesterId == userId ? f.AddresseeId : f.RequesterId)
            .ToListAsync();
        if (friendIds.Count == 0) return;

        var ev = new PresenceChangedEvent(userId, online, lastSeenAt);
        foreach (var fId in friendIds)
        {
            await Clients.Group($"user-{fId}").SendAsync("PresenceChanged", ev);
        }
    }

    /// <summary>
    /// Conversation'ı şu ana kadar okunmuş işaretle. LastReadAt user'a özgü.
    /// </summary>
    public async Task MarkConversationRead(string conversationId)
    {
        var me = CurrentUserId;
        if (!Guid.TryParse(conversationId, out var convId))
            throw new HubException("invalid_conversation_id");

        var member = await _convs.GetActiveMemberAsync(convId, me);
        if (member is null) throw new HubException("not_member");

        var now = DateTime.UtcNow;
        member.LastReadAt = now;
        await _db.SaveChangesAsync();

        var shares = await _db.Users.AsNoTracking()
            .Where(u => u.Id == me).Select(u => u.ShareReadReceipts).FirstOrDefaultAsync();
        if (!shares) return;

        await Clients.Groups(await _convs.GetLiveGroupsAsync(convId))
            .SendAsync("ConversationRead", new ConversationReadEvent(convId, me, now));
    }

    public async Task Typing(string conversationId, bool isTyping)
    {
        var me = CurrentUserId;
        if (!Guid.TryParse(conversationId, out var convId)) return;
        if (await _convs.GetActiveMemberAsync(convId, me) is null) return;

        await Clients.Groups((await _convs.GetLiveGroupsAsync(convId)).Where(g => g != $"user-{me}").ToList())
            .SendAsync("Typing", new TypingEvent(convId, me, isTyping));
    }

    // ──────────────── WebRTC voice call signaling (Sprint #12 — DM only) ────────────────
    // Teklif, cevap ve ağ adresleri cihazlar arasında şifreli gider; sunucu yalnızca taşır.
    // Cevaplanmamış teklif, uyandırılan telefon alabilsin diye kısa süre Redis'te bekler.
    // Friendship gating (ADR-016): sadece arkadaşlar birbirini arayabilir.

    public async Task OfferCall(string toUserId, string sdpOffer)
    {
        var me = CurrentUserId;
        if (!Guid.TryParse(toUserId, out var toGuid)) throw new HubException("invalid_user_id");
        if (me == toGuid) throw new HubException("cannot_call_self");
        using (var turn = Offers.AttemptAcquire(me))
            if (!turn.IsAcquired) throw new HubException("too_many_calls");
        if (!await _friends.AreAcceptedAsync(me, toGuid)) throw new HubException("not_friends");

        RequireSealed(sdpOffer);

        var callerUsername = await _db.Users.AsNoTracking()
            .Where(u => u.Id == me).Select(u => u.Username).FirstOrDefaultAsync() ?? "";

        var offer = new IncomingCallEvent(me, callerUsername, sdpOffer);
        Post(toGuid, "IncomingCall", offer);
        // Uyanan telefon teklifi hemen sorar; kayıt uyandırmadan önce biter.
        await _calls.SaveAsync(toGuid, offer);
        _ = WakeAsync(toGuid);
    }

    // Bağlantı başına tek çağrı işlenir: burada beklenen her şey aynı kişinin sonraki ağ adreslerini de bekletir.
    private void Post(Guid user, string name, object body) =>
        _ = Clients.Group($"user-{user}").SendAsync(name, body);

    private async Task WakeAsync(Guid user)
    {
        try { await _push.SendIncomingCallSignalAsync(user); }
        catch (Exception ex) { _logger.LogWarning("Arama uyandırması gönderilemedi: {Error}", ex.GetType().Name); }
    }

    private static void RequireSealed(string? payload)
    {
        if (!MessageLimits.IsSealed(payload)) throw new HubException("encryption_required");
        if (payload!.Length > MessageLimits.MaxContentLength) throw new HubException("content_too_long");
    }

    // Aynı hesabın çalmaya devam eden öteki cihazları sussun.
    private Task SettleIncomingAsync(Guid me, Guid caller)
    {
        _ = Clients.OthersInGroup($"user-{me}").SendAsync("CallHandled", new CallHandledEvent(caller));
        return _calls.ClearAsync(me, caller);
    }

    public async Task AnswerCall(string toUserId, string sdpAnswer)
    {
        var me = CurrentUserId;
        if (!Guid.TryParse(toUserId, out var toGuid)) throw new HubException("invalid_user_id");
        if (!await _friends.AreAcceptedAsync(me, toGuid)) throw new HubException("not_friends");
        RequireSealed(sdpAnswer);
        Post(toGuid, "CallAnswered", new CallAnsweredEvent(me, sdpAnswer));
        await SettleIncomingAsync(me, toGuid);
    }

    public async Task SendIceCandidate(string toUserId, string candidate)
    {
        var me = CurrentUserId;
        if (!Guid.TryParse(toUserId, out var toGuid)) return;
        if (!await _friends.AreAcceptedAsync(me, toGuid)) return;
        RequireSealed(candidate);
        Post(toGuid, "IceCandidate", new IceCandidateEvent(me, candidate));
    }

    public async Task RejectCall(string toUserId)
    {
        var me = CurrentUserId;
        if (!Guid.TryParse(toUserId, out var toGuid)) return;
        if (!await _friends.AreAcceptedAsync(me, toGuid)) return;
        Post(toGuid, "CallRejected", new CallSimpleEvent(me));
        await SettleIncomingAsync(me, toGuid);
    }

    public async Task EndCall(string toUserId)
    {
        var me = CurrentUserId;
        if (!Guid.TryParse(toUserId, out var toGuid)) return;
        if (!await _friends.AreAcceptedAsync(me, toGuid)) return;
        Post(toGuid, "CallEnded", new CallSimpleEvent(me));
        // Arayan vazgeçtiyse karşıda bekleyen teklif de geçersizdir.
        await _calls.ClearAsync(toGuid, me);
    }
}
