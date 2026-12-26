using System.Collections.Concurrent;
using Microsoft.AspNetCore.SignalR;
using Mimir.Api.Contracts;
using Mimir.Api.Hubs;
using Mimir.Api.Services.Push;

namespace Mimir.Api.Services.Pomodoro;

/// <summary> Odanın geçici tarafı: akış, bildirimler, susturulanlar. Yeniden başlatmada kaybolması zararsızdır. </summary>
public class RoomPulse(IHubContext<DmHub> hub, IPushDispatcher push)
{
    private const int FeedLength = 12;
    private static readonly TimeSpan NoticeLifetime = TimeSpan.FromMinutes(10);

    private readonly ConcurrentDictionary<Guid, List<PomodoroFeedDto>> _feeds = new();
    private readonly ConcurrentDictionary<Guid, RoomNoticeDto> _notices = new();
    private readonly ConcurrentDictionary<(Guid Conversation, Guid User), bool> _muted = new();

    public void Say(Guid conversation, string text)
    {
        var feed = _feeds.GetOrAdd(conversation, _ => []);
        lock (feed)
        {
            feed.Insert(0, new PomodoroFeedDto(DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(), text));
            if (feed.Count > FeedLength) feed.RemoveAt(FeedLength);
        }
    }

    public List<PomodoroFeedDto> Feed(Guid conversation)
    {
        if (!_feeds.TryGetValue(conversation, out var feed)) return [];
        lock (feed) return [.. feed];
    }

    public async Task NotifyAsync(IEnumerable<Guid> users, Guid conversation, string kind, string title, string text)
    {
        var notice = new RoomNoticeDto(conversation, kind, title, text, DateTimeOffset.UtcNow.ToUnixTimeMilliseconds());
        var all = users.ToList();
        foreach (var user in all) _notices[user] = notice;
        await hub.Clients.Groups(all.ConvertAll(u => $"user-{u}")).SendAsync("RoomNotice", notice);
        foreach (var user in all) await push.SendPomodoroSignalAsync(user, kind == "plan");
    }

    public RoomNoticeDto? NoticeOf(Guid user) =>
        _notices.TryGetValue(user, out var n) &&
        DateTimeOffset.UtcNow - DateTimeOffset.FromUnixTimeMilliseconds(n.AtMs) < NoticeLifetime ? n : null;

    /// <summary> Odaktaki üyeye gelen grup mesajının bildirimi molaya ertelenir. </summary>
    public void Hold(Guid conversation, Guid user) => _muted[(conversation, user)] = true;

    public async Task ReleaseAsync(Guid conversation, IEnumerable<Guid> users)
    {
        foreach (var user in users)
            if (_muted.TryRemove((conversation, user), out _))
                await push.SendNewMessageSignalAsync(user, Guid.Empty, conversation);
    }
}
