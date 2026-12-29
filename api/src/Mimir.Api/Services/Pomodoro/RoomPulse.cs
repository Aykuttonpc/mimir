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

    // Ortak müzik: yalnızca hangi videonun nerede olduğu tutulur, ses sunucudan geçmez.
    private readonly ConcurrentDictionary<Guid, Track> _music = new();
    private sealed record Track(string VideoId, TimeSpan Position, DateTime? PlayingSince, string By)
    {
        public TimeSpan At(DateTime now) => Position + (PlayingSince is { } since ? now - since : TimeSpan.Zero);
    }

    public PomodoroMusicDto? Music(Guid conversation, DateTime now) =>
        _music.TryGetValue(conversation, out var t) ? new PomodoroMusicDto(t.VideoId, (long)t.At(now).TotalMilliseconds, t.PlayingSince is null, t.By) : null;

    /// <returns> Hata kodu; olduysa null. </returns>
    public string? Play(Guid conversation, string by, PomodoroMusicRequest req, DateTime now)
    {
        if (req.Action == "play")
        {
            if (req.VideoId is null) return "invalid_video";
            _music[conversation] = new Track(req.VideoId, TimeSpan.FromSeconds(req.Seconds), now, by);
            return null;
        }
        if (!_music.TryGetValue(conversation, out var track)) return "no_music";
        if (req.Action == "stop") _music.TryRemove(conversation, out _);
        else _music.TryUpdate(conversation, track with { Position = track.At(now), PlayingSince = req.Action == "resume" ? now : null }, track);
        return null;
    }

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
