using System.Text.Json;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Mimir.Api.Domain;
using Mimir.Api.Services.Pomodoro;

namespace Mimir.Api.LevelTests;

// Dersler ve hedefler (docs/adr/030)
public partial class LevelTests
{
    private static JsonElement List(JsonElement state) => state.GetProperty("lessons");
    private static JsonElement Lesson(JsonElement state, string name) => List(state).GetProperty("items").EnumerateArray().Single(l => l.GetProperty("name").GetString() == name);
    private static JsonElement Item(JsonElement state, string text) => List(state).GetProperty("tasks").EnumerateArray().Single(t => t.GetProperty("text").GetString() == text);
    private static Guid Id(JsonElement item) => item.GetProperty("id").GetGuid();
    private static int Minutes(JsonElement state, string name) => (int)Math.Round(Lesson(state, name).GetProperty("totalSeconds").GetInt32() / 60.0);
    private static JsonElement Seat(JsonElement state, User user) => state.GetProperty("seats").EnumerateArray().Single(s => s.GetProperty("userId").GetGuid() == user.Id);

    private async Task<JsonElement> Ok(User user, HttpMethod method, string path, object? body = null)
    {
        var (status, state) = await server.CallAsync(user, method, path, body);
        Equal(200, status, $"{method} {path}");
        return state;
    }

    private async Task<Guid> AddLesson(Guid room, User user, string name) => Id(Lesson(await Ok(user, HttpMethod.Post, $"{room}/lessons", new { name }), name));

    private async Task<Guid> AddTask(Guid room, User user, string text, Guid? lessonId = null) =>
        Id(Item(await Ok(user, HttpMethod.Post, $"{room}/tasks", new { text, lessonId }), text));

    // Yazılmış kayıtlar da geri kayar; yoksa yeni süre eskisiyle çakışmış sayılırdı.
    private async Task Pass(Guid room, User user, int minutes)
    {
        await Rewind(room, minutes);
        var span = TimeSpan.FromMinutes(minutes);
        await Db(db => db.PomodoroSeats.Where(x => x.UserId == user.Id).ExecuteUpdateAsync(s => s.SetProperty(x => x.JoinedAt, x => x.JoinedAt - span)));
        await Db(db => db.PomodoroFocus.Where(f => f.UserId == user.Id).ExecuteUpdateAsync(s => s.SetProperty(x => x.EndedAt, x => x.EndedAt - span)));
        await Db(db => db.PomodoroLevels.Where(l => l.UserId == user.Id).ExecuteUpdateAsync(s => s.SetProperty(x => x.CountedUntil, x => x.CountedUntil - span)));
    }

    public async Task Ders_ve_hedef_eklenir_tiklenir_silinir()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        var lesson = await AddLesson(room, user, "Matematik");
        var first = await AddTask(room, user, "Türev 20 soru", lesson);
        await AddTask(room, user, "Limit 10 soru", lesson);
        await AddTask(room, user, "Odayı topla");

        var state = await Ok(user, HttpMethod.Put, $"{room}/tasks/{first}", new { done = true });
        Equal(true, Item(state, "Türev 20 soru").GetProperty("done").GetBoolean(), "tik");
        Equal("Türev 20 soru", List(state).GetProperty("tasks").EnumerateArray().Last().GetProperty("text").GetString(), "biten sonda");
        Equal(JsonValueKind.Null, Item(state, "Odayı topla").GetProperty("lessonId").ValueKind, "derssiz hedef");
        Equal(0, Mine(state).GetProperty("points").GetInt32(), "tik puan vermez");
        state = await Ok(user, HttpMethod.Put, $"{room}/tasks/{first}", new { done = false });
        Equal(false, Item(state, "Türev 20 soru").GetProperty("done").GetBoolean(), "geri alınan tik");

        await Ok(user, HttpMethod.Put, $"{room}/tasks/{first}", new { done = true });
        state = await Ok(user, HttpMethod.Post, $"{room}/tasks/clear", new { lessonId = lesson });
        Equal(2, List(state).GetProperty("tasks").GetArrayLength(), "bitenler silindi");
        await Ok(user, HttpMethod.Put, $"{room}/lessons/{lesson}", new { name = "  Mat\n2 " });
        state = await Ok(user, HttpMethod.Delete, $"{room}/lessons/{lesson}");
        Equal(0, List(state).GetProperty("items").GetArrayLength(), "ders silindi");
        Equal("Odayı topla", List(state).GetProperty("tasks").EnumerateArray().Single().GetProperty("text").GetString(), "dersin hedefleri de silindi");
    }

    public async Task Liste_butun_odalarda_aynidir()
    {
        var user = await server.UserAsync();
        var (a, b) = (await server.RoomAsync(0, user), await server.RoomAsync(0, user));
        await AddLesson(a, user, "Fizik");
        Lesson(await Ok(user, HttpMethod.Get, $"{b}"), "Fizik");
        await Db(db => db.Conversations.Where(c => c.Id == a).ExecuteDeleteAsync());
        Lesson(await Ok(user, HttpMethod.Get, $"{b}"), "Fizik");
    }

    public async Task Baskasinin_listesi_gorunmez_ve_degistirilemez()
    {
        var (a, b) = (await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, a, b);
        var lesson = await AddLesson(room, a, "Gizli ders");
        var task = await AddTask(room, a, "Gizli hedef", lesson);
        await Ok(a, HttpMethod.Post, $"{room}/seat");
        await Ok(b, HttpMethod.Post, $"{room}/seat");
        await Ok(a, HttpMethod.Put, $"{room}/lesson", new { lessonId = lesson });

        Equal(false, (await Ok(b, HttpMethod.Get, $"{room}")).GetRawText().Contains("Gizli"), "b listeyi görmez");
        Equal(false, (await Ok(b, HttpMethod.Get, $"{room}")).GetRawText().Contains(lesson.ToString()), "b seçili dersi görmez");
        (HttpMethod, string, object?)[] calls =
        [
            (HttpMethod.Put, $"lessons/{lesson}", new { name = "x" }), (HttpMethod.Delete, $"lessons/{lesson}", null),
            (HttpMethod.Post, "tasks", new { text = "x", lessonId = lesson }), (HttpMethod.Put, $"tasks/{task}", new { done = true }),
            (HttpMethod.Delete, $"tasks/{task}", null), (HttpMethod.Put, "lesson", new { lessonId = lesson }),
            (HttpMethod.Put, "goal", new { taskId = task }),
        ];
        foreach (var (method, path, body) in calls) Equal(404, (await server.CallAsync(b, method, $"{room}/{path}", body)).Status, $"{method} {path}");
        await Ok(b, HttpMethod.Post, $"{room}/tasks/clear", new { lessonId = lesson });
        Equal(false, Item(await Ok(a, HttpMethod.Get, $"{room}"), "Gizli hedef").GetProperty("done").GetBoolean(), "a'nın listesi durur");
        Equal(404, (await server.CallAsync(await server.UserAsync(), HttpMethod.Post, $"{room}/lessons", new { name = "x" })).Status, "üye olmayan");
    }

    public async Task Listeden_secilen_hedef_gruba_gorunur_ve_tur_sonunda_tiklenir()
    {
        var (a, b) = (await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, a, b);
        var lesson = await AddLesson(room, a, "Matematik");
        var task = await AddTask(room, a, "Türev 20 soru", lesson);
        await Ok(a, HttpMethod.Post, $"{room}/seat");
        var state = await Ok(a, HttpMethod.Put, $"{room}/goal", new { taskId = task });
        Equal(task, List(state).GetProperty("taskId").GetGuid(), "seçili hedef");
        Equal(lesson, List(state).GetProperty("lessonId").GetGuid(), "dersi de seçilir");
        Equal("Türev 20 soru", Seat(await Ok(b, HttpMethod.Get, $"{room}"), a).GetProperty("goal").GetString(), "grup hedefi görür");

        state = await Ok(a, HttpMethod.Put, $"{room}/goal/result", new { done = true });
        Equal(true, Item(state, "Türev 20 soru").GetProperty("done").GetBoolean(), "listede de tikli");
        Equal(true, state.GetProperty("feed").GetRawText().Contains("hedefini bitirdi"), "akışta görünür");
        Equal(404, (await server.CallAsync(a, HttpMethod.Put, $"{room}/goal", new { taskId = task })).Status, "biten hedef seçilmez");
        state = await Ok(a, HttpMethod.Put, $"{room}/goal/result", new { done = false });
        Equal(false, Item(state, "Türev 20 soru").GetProperty("done").GetBoolean(), "bitmedi denince tik kalkar");

        await Ok(a, HttpMethod.Put, $"{room}/tasks/{task}", new { done = true });
        Equal(true, Seat(await Ok(b, HttpMethod.Get, $"{room}"), a).GetProperty("goalDone").GetBoolean(), "listeden tik odaya yansır");
        state = await Ok(a, HttpMethod.Delete, $"{room}/tasks/{task}");
        Equal(JsonValueKind.Null, Seat(state, a).GetProperty("goal").ValueKind, "silinen hedef odadan kalkar");

        await Ok(a, HttpMethod.Put, $"{room}/goal", new { taskId = await AddTask(room, a, "İntegral", lesson) });
        state = await Ok(a, HttpMethod.Put, $"{room}/goal", new { goal = "Elle yazılan" });
        Equal(JsonValueKind.Null, List(state).GetProperty("taskId").ValueKind, "elle yazılan hedef listeye bağlı değil");
        await Ok(a, HttpMethod.Put, $"{room}/goal/result", new { done = true });
        Equal(false, Item(await Ok(a, HttpMethod.Get, $"{room}"), "İntegral").GetProperty("done").GetBoolean(), "bağsız sonuç listeyi değiştirmez");
    }

    public async Task Odak_suresi_secili_derse_yazilir_ve_tur_bolunmez()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        var (math, bio) = (await AddLesson(room, user, "Matematik"), await AddLesson(room, user, "Biyoloji"));
        await Ok(user, HttpMethod.Post, $"{room}/seat");
        await Ok(user, HttpMethod.Put, $"{room}/lesson", new { lessonId = math });
        await Ok(user, HttpMethod.Post, $"{room}/start");
        await Pass(room, user, 12);
        Equal(12, Minutes(await Ok(user, HttpMethod.Get, $"{room}"), "Matematik"), "süren tur");
        await Ok(user, HttpMethod.Put, $"{room}/lesson", new { lessonId = bio });
        await Pass(room, user, 8);
        await Ok(user, HttpMethod.Put, $"{room}/lesson", new { lessonId = (Guid?)null });
        await Pass(room, user, 5);
        await server.InScopeAsync(async s => { await s.GetRequiredService<PomodoroService>().TickAsync(room, default); return 0; });

        var state = await Ok(user, HttpMethod.Get, $"{room}");
        Equal("ShortBreak", state.GetProperty("phase").GetString(), "mola");
        Equal(12, Minutes(state, "Matematik"), "matematik");
        Equal(8, Minutes(state, "Biyoloji"), "biyoloji");
        Equal(true, Mine(state).GetProperty("points").GetInt32() is 24 or 25, "ders değiştirmek puanı değiştirmez");
        Equal(1, await Db(db => db.PomodoroFocus.CountAsync(f => f.UserId == user.Id && f.Completed)), "tur bir kez biter");

        await Ok(user, HttpMethod.Put, $"{room}/lesson", new { lessonId = math });
        await Pass(room, user, 3);
        Equal(12, Minutes(await Ok(user, HttpMethod.Get, $"{room}"), "Matematik"), "mola derse yazılmaz");
    }

    public async Task Ders_suresi_haftaya_bolunur_ve_iki_odada_bir_kez_sayilir()
    {
        var user = await server.UserAsync();
        var (a, b) = (await server.RoomAsync(0, user), await server.RoomAsync(0, user));
        var lesson = await AddLesson(a, user, "Tarih");
        // Türkiye saatiyle pazartesi 00.10'da biten 30 dakika
        var end = LevelService.StartOf(LevelService.Monday(LevelService.Today(Noon))).AddMinutes(10);
        foreach (var room in new[] { a, b })
        {
            await Db(db =>
            {
                db.PomodoroFocus.Add(new PomodoroFocus { ConversationId = room, UserId = user.Id, EndedAt = end, Seconds = 1800, LessonId = lesson });
                return db.SaveChangesAsync();
            });
            await Settle(room, end, user);
        }
        await Db(db => db.Conversations.Where(c => c.Id == a).ExecuteDeleteAsync());
        var list = await server.InScopeAsync(s => s.GetRequiredService<LessonService>().ReadAsync(user.Id, null, [], Noon, default));
        Equal((600, 1800), (list.Items[0].WeekSeconds, list.Items[0].TotalSeconds), "hafta ve toplam");
    }

    public async Task Liste_sinirlari_sunucuda_denetlenir()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        async Task Refused(string path, object body, string? error)
        {
            var (status, reply) = await server.CallAsync(user, HttpMethod.Post, $"{room}/{path}", body);
            Equal(400, status, path);
            if (error is not null) Equal(error, reply.GetProperty("error").GetString(), path);
        }
        await Refused("lessons", new { name = new string('a', 61) }, null);
        await Refused("lessons", new { name = "\u0000\u0007" }, "invalid_name");
        await Refused("tasks", new { text = new string('a', 121) }, null);
        await Refused("tasks", new { text = "   " }, null);
        for (var i = 0; i < LessonService.MaxLessons; i++) await AddLesson(room, user, $"Ders {i}");
        await Refused("lessons", new { name = "Fazla" }, "too_many_lessons");
        await Db(db =>
        {
            db.PomodoroTasks.AddRange(Enumerable.Range(0, LessonService.MaxTasks).Select(i => new PomodoroTask { UserId = user.Id, Text = $"Hedef {i}" }));
            return db.SaveChangesAsync();
        });
        await Refused("tasks", new { text = "Fazla" }, "too_many_tasks");
    }
}
