using Microsoft.EntityFrameworkCore;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Services.Email;

namespace Mimir.Api.Services.Pomodoro;

/// <summary> Bitirme günü gelen kartları sahibine uygulamadan ve e-postayla bir kez hatırlatır (docs/adr/034). </summary>
public class DueReminder(IServiceScopeFactory scopes, RoomPulse pulse, IEmailSender mail, ILogger<DueReminder> logger) : BackgroundService
{
    private static readonly TimeSpan[] Retries = [TimeSpan.FromMinutes(1), TimeSpan.FromMinutes(10)];

    protected override async Task ExecuteAsync(CancellationToken stop)
    {
        using var timer = new PeriodicTimer(TimeSpan.FromMinutes(1));
        while (await timer.WaitForNextTickAsync(stop))
        {
            try
            {
                await SendAsync(DateTime.UtcNow, stop);
            }
            catch (Exception ex) when (ex is not OperationCanceledException)
            {
                logger.LogError(ex, "Tarihi gelen kartlar hatırlatılamadı");
            }
        }
    }

    public async Task SendAsync(DateTime now, CancellationToken ct)
    {
        using var scope = scopes.CreateScope();
        var db = scope.ServiceProvider.GetRequiredService<MimirDbContext>();
        var due = db.PomodoroCards.Where(c => c.RemindAt <= now && c.State != CardState.Done);
        var cards = await (from c in due.AsNoTracking()
                           join m in db.ConversationMembers on new { c.ConversationId, UserId = c.AssigneeId ?? c.CreatedById!.Value } equals new { m.ConversationId, m.UserId }
                           join u in db.Users on m.UserId equals u.Id
                           join g in db.Conversations on c.ConversationId equals g.Id
                           where m.LeftAt == null && u.Status == UserStatus.Active
                           orderby c.DueOn, c.Priority
                           select new { c.ConversationId, c.Title, c.DueOn, User = u.Id, u.Username, u.Email, Group = g.Name }).ToListAsync(ct);
        // Önce işaretlenir: yarıda kalan gönderim aynı postayı ikinci kez yollamasın.
        await due.ExecuteUpdateAsync(s => s.SetProperty(c => c.RemindAt, (DateTime?)null), ct);

        foreach (var room in cards.GroupBy(c => (c.User, c.ConversationId)))
        {
            var titles = room.Select(c => c.Title).ToList();
            await pulse.NotifyAsync([room.Key.User], room.Key.ConversationId, "due", room.First().Group ?? "Pano",
                titles.Count == 1 ? $"Zamanı geldi, iş bitmedi: {titles[0]}" : $"{titles.Count} işin zamanı geldi, hâlâ bitmedi: {string.Join(", ", titles.Take(3))}");
        }
        // Birkaç grupta işi olan kişiye tek posta gider.
        await Task.WhenAll(cards.GroupBy(c => (c.Username, c.Email)).Select(person =>
        {
            var lines = person.Select(c => $"- {c.Title} (son gün {c.DueOn:dd.MM.yyyy})");
            var body = $"Merhaba {person.Key.Username},\n\nPanodaki şu işlerin zamanı geldi ama henüz bitmedi:\n\n{string.Join("\n", lines)}\n\n" +
                "Bitirdiysen Mimir'de kartı \"Bitti\" sütununa taşı. Yetişmeyecekse karta yeni bir tarih ver, o gün yeniden hatırlatalım.\n\n— Mimir";
            return MailAsync(person.Key.Email, person.Count() == 1 ? "Mimir: bir işin zamanı geldi" : $"Mimir: {person.Count()} işin zamanı geldi", body, ct);
        }));
    }

    private async Task MailAsync(string to, string subject, string body, CancellationToken ct)
    {
        for (var attempt = 0; ; attempt++)
        {
            try
            {
                await mail.SendAsync(to, subject, body, ct);
                return;
            }
            catch (Exception ex) when (ex is not OperationCanceledException)
            {
                logger.LogWarning(ex, "Hatırlatma postası gönderilemedi, deneme {Attempt}", attempt + 1);
                if (attempt == Retries.Length) return;
            }
            await Task.Delay(Retries[attempt], ct);
        }
    }
}
