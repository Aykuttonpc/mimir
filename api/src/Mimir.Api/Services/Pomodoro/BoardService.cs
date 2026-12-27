using Microsoft.EntityFrameworkCore;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.Services.Pomodoro;

/// <summary>
/// Grubun ortak panosu (docs/adr/034). Yazan çağrılar <see cref="PomodoroService"/> kilidinin içinden gelir;
/// olmazsa hata kodu dönerler ve hiçbir şeyi değiştirmezler.
/// </summary>
public class BoardService(MimirDbContext db)
{
    public const int MaxCards = 300;
    /// <summary> Bitenlerin yalnızca sonuncuları gönderilir; sayısı ayrıca yazılır. </summary>
    public const int ShownDone = 40;
    public const int MaxTags = 5;
    public const int MaxTagLength = 24;
    public const string Gone = "card_gone";

    public async Task<PomodoroBoardDto> ReadAsync(Guid id, Guid me, CancellationToken ct)
    {
        var members = await (from m in db.ConversationMembers.AsNoTracking()
                             join u in db.Users.AsNoTracking() on m.UserId equals u.Id
                             where m.ConversationId == id && m.LeftAt == null
                             select new { m.UserId, u.Username, m.Role }).ToDictionaryAsync(m => m.UserId, ct);
        var admin = members.TryGetValue(me, out var mine) && mine.Role != ConversationMemberRole.Member;
        var cards = db.PomodoroCards.AsNoTracking().Where(c => c.ConversationId == id);
        var open = await cards.Where(c => c.State != CardState.Done).OrderBy(c => c.Priority).ThenBy(c => c.DueOn).ThenBy(c => c.CreatedAt).ToListAsync(ct);
        var done = await cards.Where(c => c.State == CardState.Done).OrderByDescending(c => c.DoneAt).Take(ShownDone).ToListAsync(ct);
        return new PomodoroBoardDto(
            open.Concat(done).Select(c =>
            {
                var assignee = c.AssigneeId is { } a ? members.GetValueOrDefault(a) : null;
                return new PomodoroCardDto(c.Id, c.Title, c.Note, c.State.ToString(), c.Priority, assignee?.UserId, assignee?.Username,
                    c.FocusSeconds, admin || c.CreatedById == me, c.DueOn, c.Tags);
            }).ToList(),
            await cards.CountAsync(c => c.State == CardState.Done, ct),
            LevelRules.CardBonus, LevelRules.CardSeconds / 60, LevelRules.CardsPerDay,
            await TagsAsync(id, ct));
    }

    public Task<int> DueAsync(Guid id, Guid me, DateTime now, CancellationToken ct)
    {
        var today = LevelService.Today(now);
        return db.PomodoroCards.CountAsync(c => c.ConversationId == id && c.AssigneeId == me && c.State != CardState.Done && c.DueOn <= today, ct);
    }

    public Task<PomodoroCard?> CardAsync(Guid id, Guid card, CancellationToken ct) =>
        db.PomodoroCards.FirstOrDefaultAsync(c => c.Id == card && c.ConversationId == id, ct);

    /// <returns> Hata kodu ya da yeni kart. </returns>
    public async Task<(string? Error, PomodoroCard? Card)> AddAsync(Guid id, Guid me, PomodoroCardRequest req, DateTime now, CancellationToken ct)
    {
        if (Read(req.State) is not { } state) return ("invalid_state", null);
        if (Clean(req.Title) is null) return ("invalid_name", null);
        if (await db.PomodoroCards.CountAsync(c => c.ConversationId == id, ct) >= MaxCards)
        {
            // Dolan panoda en eski biten iş yer açar; açık işlere dokunulmaz.
            var oldest = await db.PomodoroCards.Where(c => c.ConversationId == id && c.State == CardState.Done).OrderBy(c => c.DoneAt).FirstOrDefaultAsync(ct);
            if (oldest is null) return ("too_many_cards", null);
            await DeleteAsync(oldest, ct);
        }
        var card = new PomodoroCard { ConversationId = id, CreatedById = me, CreatedAt = now };
        if (await FillAsync(card, req, now, ct) is { } error) return (error, null);
        db.PomodoroCards.Add(card);
        await MoveAsync(card, me, state, now, ct);
        return (null, card);
    }

    public async Task<string?> EditAsync(Guid id, Guid me, Guid cardId, PomodoroCardRequest req, DateTime now, CancellationToken ct)
    {
        if (Read(req.State) is not { } state) return "invalid_state";
        if (await CardAsync(id, cardId, ct) is not { } card) return Gone;
        if (await FillAsync(card, req, now, ct) is { } error) return error;
        await MoveAsync(card, me, state, now, ct);
        await foreach (var seat in Seats(card).WithCancellation(ct))
        {
            if (card.AssigneeId == seat.UserId) seat.Goal = card.Title;
            else (seat.Goal, seat.GoalDone, seat.CardId) = (null, null, null);
        }
        return null;
    }

    public async Task<string?> MoveAsync(Guid id, Guid me, Guid cardId, string to, DateTime now, CancellationToken ct)
    {
        if (Read(to) is not { } state) return "invalid_state";
        if (await CardAsync(id, cardId, ct) is not { } card) return Gone;
        await MoveAsync(card, me, state, now, ct);
        return null;
    }

    /// <summary> Kart şu an birinin tur hedefiyse oradaki sonucu da değişir; tur sonunda yeniden sorulmaz. </summary>
    public async Task MoveAsync(PomodoroCard card, Guid me, CardState state, DateTime now, CancellationToken ct)
    {
        if (state == card.State) return;
        if (state >= CardState.Doing) card.AssigneeId ??= me;
        var was = card.State;
        card.State = state;
        card.DoneAt = state == CardState.Done ? now : null;
        if (CardState.Done == state || CardState.Done == was) Remind(card, now);
        if (state != CardState.Done && was != CardState.Done) return;
        await foreach (var seat in Seats(card).WithCancellation(ct)) seat.GoalDone = state == CardState.Done ? true : null;
    }

    public async Task<string?> DeleteAsync(Guid id, Guid me, Guid cardId, CancellationToken ct)
    {
        if (await CardAsync(id, cardId, ct) is not { } card) return Gone;
        if (card.CreatedById != me && !await db.ConversationMembers.AnyAsync(m =>
                m.ConversationId == id && m.UserId == me && m.LeftAt == null && m.Role != ConversationMemberRole.Member, ct)) return "not_yours";
        await DeleteAsync(card, ct);
        return null;
    }

    private async Task DeleteAsync(PomodoroCard card, CancellationToken ct)
    {
        await foreach (var seat in Seats(card).WithCancellation(ct)) (seat.Goal, seat.GoalDone, seat.CardId) = (null, null, null);
        db.PomodoroCards.Remove(card);
    }

    private async Task<string?> FillAsync(PomodoroCard card, PomodoroCardRequest req, DateTime now, CancellationToken ct)
    {
        if (req.DueOn is { Year: < 2020 or > 2100 }) return "invalid_time";
        if (Clean(req.Title) is not { } title) return "invalid_name";
        if (req.AssigneeId is { } user && user != card.AssigneeId && !await db.ConversationMembers.AnyAsync(m =>
                m.ConversationId == card.ConversationId && m.UserId == user && m.LeftAt == null, ct)) return "not_member";
        if (req.Tags is { } tags)
        {
            if (tags.Any(t => t is null) || tags.Select(CleanTag).Where(t => t.Length > 0).DistinctBy(Fold).ToList() is not { Count: <= MaxTags } wanted
                || wanted.Any(t => t.Length > MaxTagLength)) return "invalid_tags";
            // "matematik" yazan, grubun "Matematik" etiketini kullanır; süzgeçte ikiye bölünmez.
            var known = (await TagsAsync(card.ConversationId, ct)).DistinctBy(Fold).ToDictionary(Fold);
            card.Tags = wanted.Select(t => known.GetValueOrDefault(Fold(t), t)).ToList();
        }
        card.Title = title;
        card.Note = string.IsNullOrWhiteSpace(req.Note) ? null : string.Concat(req.Note.Where(c => c == '\n' || !char.IsControl(c))).Trim();
        card.Priority = req.Priority;
        card.AssigneeId = req.AssigneeId;
        if (card.DueOn != req.DueOn)
        {
            card.DueOn = req.DueOn;
            Remind(card, now);
        }
        return null;
    }

    private Task<List<string>> TagsAsync(Guid id, CancellationToken ct) =>
        db.PomodoroCards.Where(c => c.ConversationId == id).SelectMany(c => c.Tags).Distinct().OrderBy(t => t).ToListAsync(ct);

    private static string CleanTag(string tag) =>
        string.Join(' ', string.Concat(tag.Select(c => char.IsControl(c) ? ' ' : c)).Split(' ', StringSplitOptions.RemoveEmptyEntries)).TrimStart('#', ' ');

    // Sunucu dil bilgisi taşımaz; Türkçedeki dört i elle birleştirilir.
    private static string Fold(string tag) => tag.Replace('İ', 'i').Replace('I', 'i').Replace('ı', 'i').ToLowerInvariant();

    // Sabah dokuzda hatırlatılır. O saat geçmişse ertesi sabaha kalır; tarihi şimdi yazan zaten biliyor.
    private static void Remind(PomodoroCard card, DateTime now)
    {
        card.RemindAt = null;
        if (card.State == CardState.Done || card.DueOn is not { } day) return;
        static DateTime Morning(DateOnly d) => LevelService.StartOf(d).AddHours(9);
        var today = LevelService.Today(now);
        card.RemindAt = Morning(day) > now ? Morning(day) : Morning(today) > now ? Morning(today) : Morning(today.AddDays(1));
    }

    private IAsyncEnumerable<PomodoroSeat> Seats(PomodoroCard card) => db.PomodoroSeats.Where(s => s.CardId == card.Id).AsAsyncEnumerable();

    // Enum.TryParse sayıları da kabul ederdi.
    private static CardState? Read(string state) => Enum.GetValues<CardState>().Cast<CardState?>().FirstOrDefault(s => s.ToString() == state);

    private static string? Clean(string text) => LessonService.Clean(text);
}
