using System.Text.Json;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Hosting;
using Mimir.Api.Domain;
using Mimir.Api.Services.Pomodoro;

namespace Mimir.Api.LevelTests;

// Ortak pano, tur başı hedef ve kayıt defteri (docs/adr/034)
public partial class LevelTests
{
    private static JsonElement Card(JsonElement board, string title) => board.GetProperty("cards").EnumerateArray().Single(c => c.GetProperty("title").GetString() == title);
    private static string? State(JsonElement board, string title) => Card(board, title).GetProperty("state").GetString();
    private static bool Asks(JsonElement state) => state.GetProperty("askGoal").GetBoolean();
    private Task<JsonElement> Board(Guid room, User user) => Ok(user, HttpMethod.Get, $"{room}/board");
    private Task<JsonElement> Look(Guid room, User user) => Ok(user, HttpMethod.Get, $"{room}");
    private Task<JsonElement> Move(Guid room, User user, Guid card, string state) => Ok(user, HttpMethod.Put, $"{room}/cards/{card}/state", new { state });

    private async Task<Guid> AddCard(Guid room, User user, string title, string state = "Todo", Guid? assigneeId = null) =>
        Id(Card(await Ok(user, HttpMethod.Post, $"{room}/cards", new { title, state, assigneeId }), title));

    private async Task Refused(int status, string error, User user, HttpMethod method, string path, object? body = null)
    {
        var (got, reply) = await server.CallAsync(user, method, path, body);
        Equal(status, got, $"{method} {path}");
        Equal(error, reply.GetProperty("error").GetString(), "hata kodu");
    }

    private async Task Sit(Guid room, params User[] users)
    {
        foreach (var user in users) await Ok(user, HttpMethod.Post, $"{room}/seat");
        await Ok(users[0], HttpMethod.Post, $"{room}/start");
    }

    public async Task Panoyu_butun_grup_gorur_ve_tasir()
    {
        var (ali, ece, yabanci) = (await server.UserAsync(), await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, ali, ece);
        var id = await AddCard(room, ali, "Sunumu hazırla");

        var board = await Move(room, ece, id, "Doing");
        Equal(ece.Id, Card(board, "Sunumu hazırla").GetProperty("assigneeId").GetGuid(), "başlayan üstlenir");
        Equal("Doing", State(await Board(room, ali), "Sunumu hazırla"), "öteki üye de görür");
        await Refused(400, "invalid_state", ece, HttpMethod.Put, $"{room}/cards/{id}/state", new { state = "2" });
        await Refused(400, "not_member", ece, HttpMethod.Put, $"{room}/cards/{id}", new { title = "x", state = "Todo", assigneeId = yabanci.Id });
        Equal("Doing", State(await Board(room, ali), "Sunumu hazırla"), "olmayan düzenleme iz bırakmaz");
        await Refused(400, "not_yours", ece, HttpMethod.Delete, $"{room}/cards/{id}");

        Equal(404, (await server.CallAsync(yabanci, HttpMethod.Get, $"{room}/board")).Item1, "üye olmayan göremez");
        Equal(404, (await server.CallAsync(yabanci, HttpMethod.Get, $"{room}/logbook")).Item1, "üye olmayan defteri göremez");
        var other = await server.RoomAsync(0, yabanci);
        await Refused(404, "card_gone", yabanci, HttpMethod.Put, $"{other}/cards/{id}/state", new { state = "Done" });
        board = await Ok(ali, HttpMethod.Delete, $"{room}/cards/{id}");
        Equal(0, board.GetProperty("cards").GetArrayLength(), "açan silebilir");
    }

    public async Task Kartlara_etiket_eklenir()
    {
        var (ali, ece) = (await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, ali, ece);
        static string Tags(JsonElement e) => string.Join(",", e.GetProperty("tags").EnumerateArray().Select(t => t.GetString()));

        var board = await Ok(ali, HttpMethod.Post, $"{room}/cards", new { title = "Türev", tags = new[] { " Matematik ", "matematik", "#Sınav  haftası", "" } });
        Equal("Matematik,Sınav haftası", Tags(Card(board, "Türev")), "boşluk ve tekrar temizlenir");
        board = await Ok(ece, HttpMethod.Post, $"{room}/cards", new { title = "İntegral", tags = new[] { "MATEMATİK", "Kodlama" } });
        Equal("Matematik,Kodlama", Tags(Card(board, "İntegral")), "grubun yazımı kullanılır");
        Equal("Kodlama,Matematik,Sınav haftası", Tags(board), "panodaki etiketler");

        var id = Id(Card(board, "Türev"));
        board = await Ok(ece, HttpMethod.Put, $"{room}/cards/{id}", new { title = "Türev", state = "Todo" });
        Equal("Matematik,Sınav haftası", Tags(Card(board, "Türev")), "eski uygulama etiketi silmez");
        board = await Ok(ece, HttpMethod.Put, $"{room}/cards/{id}", new { title = "Türev", state = "Todo", tags = Array.Empty<string>() });
        Equal("Kodlama,Matematik", Tags(board), "kullanılmayan etiket listeden düşer");

        await Refused(400, "invalid_tags", ali, HttpMethod.Put, $"{room}/cards/{id}", new { title = "Türev", state = "Todo", tags = new[] { "1", "2", "3", "4", "5", "6" } });
        await Refused(400, "invalid_tags", ali, HttpMethod.Put, $"{room}/cards/{id}", new { title = "Türev", state = "Todo", tags = new[] { new string('a', 25) } });
    }

    public async Task Dolu_panoda_eski_biten_yer_acar()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        await Db(async db =>
        {
            for (var i = 0; i < BoardService.MaxCards; i++) db.PomodoroCards.Add(new PomodoroCard { ConversationId = room, Title = $"iş {i}", State = i == 7 ? CardState.Done : CardState.Todo, DoneAt = i == 7 ? DateTime.UtcNow : null });
            return await db.SaveChangesAsync();
        });
        await AddCard(room, user, "yeni");
        Equal(0, (await Board(room, user)).GetProperty("doneCount").GetInt32(), "biten silindi");
        await Refused(400, "too_many_cards", user, HttpMethod.Post, $"{room}/cards", new { title = "bir tane daha" });
    }

    public async Task Tur_basinda_hedef_sorulur()
    {
        var (ali, ece) = (await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, ali, ece);
        Equal(false, Asks(await Ok(ali, HttpMethod.Post, $"{room}/seat")), "tur başlamadan sorulmaz");
        await Sit(room, ali, ece);
        Equal(true, Asks(await Look(room, ali)), "tur başlayınca sorulur");

        Equal(false, Asks(await Ok(ali, HttpMethod.Put, $"{room}/goal", new { none = true })), "hedefim yok diyene");
        Equal(true, Asks(await Look(room, ece)), "ötekine hâlâ sorulur");

        var state = await Ok(ece, HttpMethod.Put, $"{room}/goal", new { goal = "Deney raporu", addCard = true });
        Equal(false, Asks(state), "hedef yazana");
        Equal("Deney raporu", Seat(state, ece).GetProperty("goal").GetString(), "hedef koltukta");
        Equal("Doing", State(await Board(room, ali), "Deney raporu"), "yazılan hedef panoda");

        await Ok(ali, HttpMethod.Post, $"{room}/skip");
        state = await Ok(ali, HttpMethod.Post, $"{room}/skip");
        Equal(true, Asks(state), "yeni turda yeniden sorulur");
        Equal("Doing", State(await Board(room, ali), "Deney raporu"), "bitmeyen kart yapılıyor'da kalır");
    }

    public async Task Baskasinin_karti_hedef_olmaz()
    {
        var (ali, ece) = (await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, ali, ece);
        var hers = await AddCard(room, ali, "Ece'nin işi", assigneeId: ece.Id);
        var free = await AddCard(room, ece, "Boştaki iş", "Backlog");
        await Sit(room, ali);
        await Refused(400, "card_taken", ali, HttpMethod.Put, $"{room}/goal", new { cardId = hers });
        var state = await Ok(ali, HttpMethod.Put, $"{room}/goal", new { cardId = free });
        Equal(free, state.GetProperty("goalCardId").GetGuid(), "seçili kart");
        var card = Card(await Board(room, ali), "Boştaki iş");
        Equal("Doing", card.GetProperty("state").GetString(), "seçilen kart yapılıyor'a geçer");
        Equal(ali.Id, card.GetProperty("assigneeId").GetGuid(), "seçen üstlenir");
        await Ok(ece, HttpMethod.Delete, $"{room}/cards/{free}");
        Equal(JsonValueKind.Null, Seat(await Look(room, ali), ali).GetProperty("goal").ValueKind, "silinen kart hedeften düşer");
    }

    public async Task Yaptim_diyince_kart_biter_ve_puan_gelir()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        await Sit(room, user);
        await Ok(user, HttpMethod.Put, $"{room}/goal", new { goal = "Türev testi", addCard = true });
        await Pass(room, user, 20);
        var state = await Ok(user, HttpMethod.Put, $"{room}/goal/result", new { done = true });
        Equal(20 + LevelRules.CardBonus, Mine(state).GetProperty("points").GetInt32(), "20 dakika ve kart");
        var board = await Board(room, user);
        Equal("Done", State(board, "Türev testi"), "kart bitti");
        Equal(20, Card(board, "Türev testi").GetProperty("focusSeconds").GetInt32() / 60, "karta yazılan süre");

        var id = Id(Card(board, "Türev testi"));
        await Move(room, user, id, "Doing");
        Equal(JsonValueKind.Null, Seat(await Look(room, user), user).GetProperty("goalDone").ValueKind, "geri açılan hedef");
        await Move(room, user, id, "Done");
        state = await Look(room, user);
        Equal(true, Seat(state, user).GetProperty("goalDone").GetBoolean(), "panodan biten hedef");
        Equal(20 + LevelRules.CardBonus, Mine(state).GetProperty("points").GetInt32(), "aynı kart ikinci kez puan vermez");
    }

    public async Task Calisilmamis_kart_puan_vermez()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        await Move(room, user, await AddCard(room, user, "Boş kart"), "Done");
        Equal(0, Mine(await Look(room, user)).GetProperty("points").GetInt32(), "üzerinde çalışılmadı");
    }

    public async Task Erken_biten_kart_tur_surerken_puanini_alir()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        await Sit(room, user);
        await Ok(user, HttpMethod.Put, $"{room}/goal", new { goal = "Kısa iş", addCard = true });
        await Pass(room, user, 4);
        Equal(4, Mine(await Ok(user, HttpMethod.Put, $"{room}/goal/result", new { done = true })).GetProperty("points").GetInt32(), "4 dakika yetmez");
        await Pass(room, user, 8);
        Equal(12 + LevelRules.CardBonus, Mine(await Ok(user, HttpMethod.Post, $"{room}/pause")).GetProperty("points").GetInt32(), "süre dolunca");
    }

    public async Task Gunde_belirli_sayida_kart_puan_verir()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        for (var i = 0; i < LevelRules.CardsPerDay + 2; i++)
        {
            var id = await AddCard(room, user, $"iş {i}", "Doing");
            await Db(db => db.PomodoroCards.Where(c => c.Id == id).ExecuteUpdateAsync(s => s.SetProperty(c => c.FocusSeconds, 3600)));
            await Move(room, user, id, "Done");
        }
        Equal(LevelRules.CardsPerDay * LevelRules.CardBonus, Mine(await Look(room, user)).GetProperty("points").GetInt32(), "günlük sınır");
    }

    private Task Remind(DateTime now) => server.InScopeAsync(async s =>
    {
        await s.GetServices<IHostedService>().OfType<DueReminder>().Single().SendAsync(now, default);
        return true;
    });

    public async Task Gunu_gelen_kart_bir_kez_hatirlatilir()
    {
        var (ali, ece) = (await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, ali, ece);
        // Sunucunun kendi saatine yakalanmasın diye uzak bir gün.
        var day = LevelService.Today(DateTime.UtcNow).AddDays(400);
        var morning = LevelService.StartOf(day).AddHours(9);
        async Task<Guid> Due(string title, User who) => Id(Card(await Ok(ali, HttpMethod.Post, $"{room}/cards", new { title, state = "Todo", assigneeId = who.Id, dueOn = day }), title));
        var late = await Due("Rapor teslimi", ece);
        await Move(room, ece, await Due("Biten iş", ece), "Done");
        Equal(day.ToString("yyyy-MM-dd"), Card(await Board(room, ece), "Rapor teslimi").GetProperty("dueOn").GetString(), "tarih herkese görünür");

        await Remind(morning.AddMinutes(-1));
        Equal(0, server.Mails(ece.Username, "Rapor teslimi"), "günü gelmeden");
        await Remind(morning);
        await Remind(morning.AddMinutes(1));
        Equal(1, server.Mails(ece.Username, "Rapor teslimi"), "bir kez posta");
        Equal(0, server.Mails(ece.Username, "Biten iş"), "biten iş");
        Equal(0, server.Mails(ali.Username, "Rapor teslimi"), "yalnızca üstlenene");
        var notice = await server.InScopeAsync(s => Task.FromResult(s.GetRequiredService<RoomPulse>().NoticeOf(ece.Id)));
        Equal("due", notice?.Kind, "uygulama uyarısı");

        // Yeni tarih yeniden hatırlatır.
        await Ok(ece, HttpMethod.Put, $"{room}/cards/{late}", new { title = "Rapor teslimi", state = "Todo", assigneeId = ece.Id, dueOn = day.AddDays(2) });
        await Remind(morning.AddDays(2));
        Equal(2, server.Mails(ece.Username, "Rapor teslimi"), "yeni tarihte yeniden");
    }

    public async Task Gecmis_tarih_odada_sayilir()
    {
        var (ali, ece) = (await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, ali, ece);
        var today = LevelService.Today(DateTime.UtcNow);
        async Task Due(string title, DateOnly day) => await Ok(ali, HttpMethod.Post, $"{room}/cards", new { title, state = "Todo", assigneeId = ece.Id, dueOn = day });
        await Due("bugün", today);
        await Due("dün", today.AddDays(-1));
        await Due("yarın", today.AddDays(1));
        Equal(2, (await Look(room, ece)).GetProperty("dueCards").GetInt32(), "günü gelen");
        Equal(0, (await Look(room, ali)).GetProperty("dueCards").GetInt32(), "başkasının işi");
        Equal(true, await Db(db => db.PomodoroCards.Where(c => c.ConversationId == room).AllAsync(c => c.RemindAt > DateTime.UtcNow)), "hemen hatırlatılmaz");
    }

    // ───── Kayıt defteri ─────

    private async Task<List<JsonElement>> Pages(Guid room, User user, DateTime when) =>
        (await Ok(user, HttpMethod.Get, $"{room}/logbook?month={when.AddHours(3):yyyy-MM}")).GetProperty("sessions").EnumerateArray().ToList();

    private static JsonElement Person(JsonElement page, User user) => page.GetProperty("people").EnumerateArray().Single(p => p.GetProperty("userId").GetGuid() == user.Id);
    private static int Stayed(JsonElement page, User user) => (int)Math.Round(Person(page, user).GetProperty("staySeconds").GetInt32() / 60.0);

    public async Task Defter_kimin_ne_kadar_kaldigini_yazar()
    {
        var (ali, ece) = (await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, ali, ece);
        await Db(async db =>
        {
            void Visit(User user, int from, int to) => db.PomodoroVisits.Add(new PomodoroVisit { ConversationId = room, UserId = user.Id, JoinedAt = Noon.AddMinutes(from), LeftAt = Noon.AddMinutes(to) });
            Visit(ali, 0, 60);
            Visit(ece, 20, 50);
            Visit(ece, 55, 90);
            Visit(ali, 300, 310);
            db.PomodoroFocus.Add(new PomodoroFocus { ConversationId = room, UserId = ali.Id, EndedAt = Noon.AddMinutes(25), Seconds = 25 * 60, Completed = true });
            // Defterden önceki kayıt: yalnızca odak süresi bilinir.
            db.PomodoroFocus.Add(new PomodoroFocus { ConversationId = room, UserId = ece.Id, EndedAt = Noon.AddDays(-3), Seconds = 25 * 60 });
            db.PomodoroCards.Add(new PomodoroCard { ConversationId = room, Title = "Rapor", AssigneeId = ali.Id, State = CardState.Done, DoneAt = Noon.AddMinutes(30) });
            return await db.SaveChangesAsync();
        });
        var pages = await Pages(room, ece, Noon);
        Equal(3, pages.Count, "oturum sayısı");
        Equal(10, Stayed(pages[0], ali), "en yeni üstte");
        Equal(60, Stayed(pages[1], ali), "odak ile oturuş iki kez sayılmaz");
        Equal(65, Stayed(pages[1], ece), "iki parça toplanır");
        Equal(25 * 60, Person(pages[1], ali).GetProperty("focusSeconds").GetInt32(), "odak");
        Equal(1, Person(pages[1], ali).GetProperty("rounds").GetInt32(), "tur");
        Equal("Rapor", Person(pages[1], ali).GetProperty("done").EnumerateArray().Single().GetString(), "o oturumda biten kart");
        Equal(25, Stayed(pages[2], ece), "eski kayıt");
        Equal(0, (await Pages(room, ece, Noon.AddMonths(1))).Count, "başka ay");
        await Refused(400, "invalid_time", ece, HttpMethod.Get, $"{room}/logbook?month=x");
    }

    public async Task Cikan_deftere_yazilir_unutulan_koltuk_sismez()
    {
        var (ali, ece) = (await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, ali, ece);
        await Ok(ali, HttpMethod.Post, $"{room}/seat");
        await Ok(ece, HttpMethod.Post, $"{room}/seat");
        var now = DateTime.UtcNow;
        await Db(db => db.PomodoroSeats.Where(s => s.UserId == ali.Id).ExecuteUpdateAsync(s => s.SetProperty(x => x.JoinedAt, now.AddMinutes(-40))));
        // Ece üç gün önce uygulamayı kapatmış, koltuktan kalkmamış.
        await Db(db => db.PomodoroSeats.Where(s => s.UserId == ece.Id).ExecuteUpdateAsync(s => s
            .SetProperty(x => x.JoinedAt, now.AddDays(-3).AddMinutes(-30)).SetProperty(x => x.LastSeenAt, now.AddDays(-3))));
        await Ok(ali, HttpMethod.Delete, $"{room}/seat");
        await Ok(ece, HttpMethod.Post, $"{room}/seen");

        var visits = await Db(db => db.PomodoroVisits.AsNoTracking().Where(v => v.ConversationId == room).ToListAsync());
        Equal(40, (int)Math.Round((visits.Single(v => v.UserId == ali.Id) is var a ? a.LeftAt - a.JoinedAt : default).TotalMinutes), "çıkanın süresi");
        Equal(30, (int)Math.Round((visits.Single(v => v.UserId == ece.Id) is var e ? e.LeftAt - e.JoinedAt : default).TotalMinutes), "son görüldüğü ana kadar");
        Equal(true, await Db(db => db.PomodoroSeats.AnyAsync(s => s.UserId == ece.Id && s.JoinedAt > now.AddMinutes(-1))), "dönen yeniden başlar");
    }
}
