using System.Text.Json;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Services.Pomodoro;

namespace Mimir.Api.LevelTests;

public partial class LevelTests(TestServer server)
{
    // Türkiye saatiyle çarşamba öğlen; gün ve hafta sınırı sınamanın çalıştığı saate bağlı kalmasın.
    private static readonly DateTime Noon = new(2026, 1, 14, 9, 0, 0, DateTimeKind.Utc);

    private static void Equal<T>(T expected, T actual, string what)
    {
        if (!EqualityComparer<T>.Default.Equals(expected, actual)) throw new CheckFailed($"{what}: beklenen {expected}, gelen {actual}");
    }

    private Task<T> Db<T>(Func<MimirDbContext, Task<T>> work) => server.InScopeAsync(s => work(s.GetRequiredService<MimirDbContext>()));

    private Task Record(Guid room, User user, DateTime end, double minutes) => Db(db =>
    {
        db.PomodoroFocus.Add(new PomodoroFocus { ConversationId = room, UserId = user.Id, EndedAt = end, Seconds = (int)(minutes * 60) });
        return db.SaveChangesAsync();
    });

    private Task Settle(Guid room, DateTime now, params User[] users) => server.InScopeAsync(async s =>
    {
        var row = await s.GetRequiredService<MimirDbContext>().PomodoroRooms.FindAsync(room);
        await s.GetRequiredService<LevelService>().SettleAsync(users.Select(u => u.Id), row, now, default);
        return 0;
    });

    private async Task Work(Guid room, User user, DateTime end, double minutes)
    {
        await Record(room, user, end, minutes);
        await Settle(room, end, user);
    }

    private Task Goal(User user, int minutes, DateTime now, int live = 0) => server.InScopeAsync(async s =>
    {
        await s.GetRequiredService<LevelService>().GoalAsync(user.Id, minutes, _ => live, now, default);
        return await s.GetRequiredService<MimirDbContext>().SaveChangesAsync();
    });

    private Task<PomodoroLevelsDto> Read(Guid room, User user, DateTime now) => server.InScopeAsync(async s =>
    {
        var db = s.GetRequiredService<MimirDbContext>();
        var row = await db.PomodoroRooms.AsNoTracking().FirstAsync(r => r.ConversationId == room);
        return await s.GetRequiredService<LevelService>().ReadAsync(row, user.Id, [user.Id], _ => 0, now, default);
    });

    // ───── Puan ─────

    public async Task Odak_dakikasi_puan_olur()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        await Work(room, user, Noon, 100);
        var mine = (await Read(room, user, Noon)).Mine;
        Equal(100, mine.Points, "puan");
        Equal(2, mine.Level, "seviye");
        Equal(300, mine.NextPoints, "sonraki kademe");
    }

    public async Task Kisa_turlar_ayni_surenin_puanindan_fazlasini_vermez()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        for (var i = 1; i <= 90; i++) await Record(room, user, Noon.AddSeconds(i * 20), 1 / 3.0);
        await Settle(room, Noon.AddMinutes(30), user);
        await Settle(room, Noon.AddMinutes(30), user);
        Equal(30, (await Read(room, user, Noon.AddMinutes(30))).Mine.Points, "90 × 20 saniye");
    }

    public async Task Ayni_sure_iki_odada_bir_kez_sayilir()
    {
        var user = await server.UserAsync();
        var (a, b) = (await server.RoomAsync(0, user), await server.RoomAsync(0, user));
        await Work(a, user, Noon, 25);
        await Work(b, user, Noon.AddMinutes(10), 25);
        Equal(35, (await Read(a, user, Noon.AddMinutes(10))).Mine.Points, "11.35–12.10 arası");
    }

    public async Task Silinen_grup_seviyeyi_geri_almaz_ve_yeniden_saydirmaz()
    {
        var user = await server.UserAsync();
        var (a, b) = (await server.RoomAsync(0, user), await server.RoomAsync(0, user));
        await Work(a, user, Noon, 60);
        await Db(db => db.Conversations.Where(c => c.Id == a).ExecuteDeleteAsync());
        await Work(b, user, Noon.AddMinutes(1), 60);
        Equal(61, (await Read(b, user, Noon.AddMinutes(1))).Mine.Points, "puan");
    }

    public async Task Gunde_en_cok_on_iki_saat_sayilir()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        for (var i = 0; i < 5; i++) await Record(room, user, Noon.AddHours(i * 3 - 3), 180);
        await Settle(room, Noon.AddHours(9), user);
        Equal(720, (await Read(room, user, Noon.AddHours(9))).Mine.Points, "puan");
    }

    public async Task Eski_kayitlar_acilista_sayilir()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        for (var i = 0; i < 8; i++) await Record(room, user, Noon.AddDays(-i), 50);
        for (var i = 0; i < 2; i++)
            await server.InScopeAsync(async s => { await s.GetRequiredService<PomodoroService>().CatchUpAsync(default); return 0; });
        var mine = (await Read(room, user, Noon)).Mine;
        Equal(400, mine.Points, "puan");
        Equal(8, mine.StreakDays, "seri");
        Equal(true, mine.Badges.Single(b => b.Icon == "cekic").Earned, "7 günlük rozet");
        Equal(0, await server.InScopeAsync(async s => (await s.GetRequiredService<LevelService>().PendingAsync(default)).Count), "bekleyen");
    }

    // ───── Gün ve seri ─────

    public async Task Gece_yarisini_asan_tur_iki_gune_bolunur()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        var midnight = new DateTime(2026, 1, 13, 21, 0, 0, DateTimeKind.Utc);
        await Work(room, user, midnight.AddMinutes(20), 50);
        var days = await Db(db => db.PomodoroDays.Where(d => d.UserId == user.Id).OrderBy(d => d.Day).ToListAsync());
        Equal("2026-01-13=30, 2026-01-14=20", string.Join(", ", days.Select(d => $"{d.Day:yyyy-MM-dd}={d.Seconds / 60}")), "günler");
        Equal(2, (await Read(room, user, Noon)).Mine.StreakDays, "seri");
    }

    public async Task Seri_on_bes_dakika_ister_ve_bir_gun_bosta_sifirlanir()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        await Work(room, user, Noon.AddDays(-2), 15);
        await Work(room, user, Noon.AddDays(-1), 15);
        await Work(room, user, Noon, 14);
        Equal(2, (await Read(room, user, Noon)).Mine.StreakDays, "bugün eksikken korunan seri");
        Equal(0, (await Read(room, user, Noon.AddDays(1))).Mine.StreakDays, "boş geçen günden sonra");
        Equal(2, (await Read(room, user, Noon.AddDays(1))).Mine.BestStreakDays, "en uzun seri");
    }

    // ───── Günlük hedef ─────

    public async Task Gunluk_hedef_bonusu_gunde_bir_kez()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        await Goal(user, 50, Noon.AddHours(-3));
        await Work(room, user, Noon, 50);
        Equal(60, (await Read(room, user, Noon)).Mine.Points, "50 + 10 bonus");
        await Goal(user, 100, Noon);
        await Work(room, user, Noon.AddHours(2), 60);
        var mine = (await Read(room, user, Noon.AddHours(2))).Mine;
        Equal(120, mine.Points, "aynı gün ikinci bonus yok");
        Equal(100, mine.TomorrowGoalMinutes, "yeni hedef yarına");
        await Work(room, user, Noon.AddDays(1), 100);
        Equal(240, (await Read(room, user, Noon.AddDays(1))).Mine.Points, "ertesi gün 100 + 20");
    }

    public async Task Hedefi_gun_icinde_kucultmek_bonus_getirmez()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        await Goal(user, 200, Noon.AddHours(-3));
        await Work(room, user, Noon, 60);
        await Goal(user, 15, Noon);
        await Goal(user, 0, Noon);
        await Goal(user, 30, Noon);
        await Work(room, user, Noon.AddMinutes(30), 20);
        var mine = (await Read(room, user, Noon.AddMinutes(30))).Mine;
        Equal(80, mine.Points, "puan");
        Equal(200, mine.GoalMinutes, "bugünün hedefi");
        Equal(30, mine.TomorrowGoalMinutes, "yarının hedefi");
    }

    public async Task Zaten_calisilmis_sure_hedef_yapilamaz()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        await Work(room, user, Noon, 40);
        await Goal(user, 45, Noon.AddMinutes(6), live: 6 * 60);
        await Work(room, user, Noon.AddMinutes(20), 20);
        var mine = (await Read(room, user, Noon.AddMinutes(20))).Mine;
        Equal(60, mine.Points, "puan");
        Equal(0, mine.GoalMinutes, "bugün hedef yok");
    }

    public async Task Bugun_konan_hedef_dunun_dakikasina_bonus_vermez()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        var midnight = new DateTime(2026, 1, 13, 21, 0, 0, DateTimeKind.Utc);
        await Goal(user, 30, midnight.AddMinutes(5));
        await Goal(user, 60, midnight.AddMinutes(5));
        await Work(room, user, midnight.AddMinutes(10), 110);
        Equal(110, (await Read(room, user, Noon)).Mine.Points, "puan");
    }

    // ───── Haftalık grup hedefi ─────

    private Task WeekGoal(Guid room, int minutes, DateTime now) => server.InScopeAsync(async s =>
    {
        var db = s.GetRequiredService<MimirDbContext>();
        var row = (await db.PomodoroRooms.FindAsync(room))!;
        await s.GetRequiredService<LevelService>().WeekGoalAsync(row, minutes, 0, now, default);
        row.WeeklyGoalMinutes = minutes;
        return await db.SaveChangesAsync();
    });

    public async Task Haftalik_hedef_calisan_herkese_bir_kez_bonus_verir()
    {
        var (a, b, c) = (await server.UserAsync(), await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(100, a, b, c);
        await Work(room, c, Noon, 5);
        await Work(room, a, Noon, 40);
        Equal(false, (await Read(room, a, Noon)).WeekDone, "45 dakikada");
        await Work(room, b, Noon.AddHours(1), 60);
        await Work(room, a, Noon.AddHours(2), 10);
        Equal(110, (await Read(room, a, Noon.AddHours(2))).Mine.Points, "a: 50 + 60");
        Equal(120, (await Read(room, b, Noon.AddHours(2))).Mine.Points, "b: 60 + 60");
        Equal(5, (await Read(room, c, Noon.AddHours(2))).Mine.Points, "c: 5 dakika bonusa yetmez");
        await Work(room, c, Noon.AddHours(3), 20);
        Equal(85, (await Read(room, c, Noon.AddHours(3))).Mine.Points, "c: 25 dakikaya ulaşınca");
    }

    public async Task Haftalik_bonus_iki_gruptan_alinmaz()
    {
        var user = await server.UserAsync();
        var (a, b) = (await server.RoomAsync(30, user), await server.RoomAsync(30, user));
        await Work(a, user, Noon, 30);
        await Work(b, user, Noon.AddHours(1), 30);
        Equal(120, (await Read(b, user, Noon.AddHours(1))).Mine.Points, "60 + tek bonus");
        await Work(b, user, Noon.AddDays(7), 30);
        Equal(210, (await Read(b, user, Noon.AddDays(7))).Mine.Points, "sonraki hafta yeniden");
    }

    public async Task Haftalik_hedefi_hafta_icinde_kucultmek_bonus_getirmez()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(600, user);
        await Work(room, user, Noon, 60);
        await WeekGoal(room, 60, Noon);
        await Work(room, user, Noon.AddHours(1), 30);
        var levels = await Read(room, user, Noon.AddHours(1));
        Equal(90, levels.Mine.Points, "puan");
        Equal(600, levels.WeekGoalMinutes, "bu haftanın bonus hedefi");
        await Work(room, user, Noon.AddDays(7), 60);
        Equal(210, (await Read(room, user, Noon.AddDays(7))).Mine.Points, "küçük hedef sonraki hafta geçerli");
    }

    // ───── Uçlar ─────

    private Task Rewind(Guid room, int minutes) => Db(async db =>
    {
        var span = TimeSpan.FromMinutes(minutes);
        await db.PomodoroSeats.Where(s => s.ConversationId == room).ExecuteUpdateAsync(s => s.SetProperty(x => x.CountedFrom, x => x.CountedFrom - span));
        return await db.PomodoroRooms.Where(r => r.ConversationId == room).ExecuteUpdateAsync(s => s
            .SetProperty(x => x.PhaseStartedAt, x => x.PhaseStartedAt - span).SetProperty(x => x.PhaseEndsAt, x => x.PhaseEndsAt - span));
    });

    private static JsonElement Mine(JsonElement state) => state.GetProperty("levels").GetProperty("mine");

    public async Task Sure_sunucuda_olculur_ve_tur_bitince_puana_doner()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        await server.CallAsync(user, HttpMethod.Post, $"{room}/seat");
        await server.CallAsync(user, HttpMethod.Post, $"{room}/start", new { points = 9999, seconds = 9999 });
        for (var i = 0; i < 5; i++)
        {
            await server.CallAsync(user, HttpMethod.Post, $"{room}/stop");
            await server.CallAsync(user, HttpMethod.Post, $"{room}/start");
        }
        var (_, state) = await server.CallAsync(user, HttpMethod.Get, $"{room}");
        Equal(0, Mine(state).GetProperty("points").GetInt32(), "başlat/bitir");
        await Rewind(room, 26);
        for (var i = 0; i < 50 && state.GetProperty("phase").GetString() == "Focus"; i++)
        {
            await Task.Delay(100);
            (_, state) = await server.CallAsync(user, HttpMethod.Get, $"{room}");
        }
        Equal("ShortBreak", state.GetProperty("phase").GetString(), "evre");
        // Tur gece yarısını aşarsa iki günün artan saniyeleri birer dakika etmez.
        var points = Mine(state).GetProperty("points").GetInt32();
        Equal(true, points is 24 or 25, $"25 dakikalık turun puanı {points}");
    }

    public async Task Yeni_sure_istenirse_suren_turu_bastan_baslatir()
    {
        var user = await server.UserAsync();
        var room = await server.RoomAsync(0, user);
        await server.CallAsync(user, HttpMethod.Post, $"{room}/seat");
        await server.CallAsync(user, HttpMethod.Post, $"{room}/start");
        await Rewind(room, 10);
        async Task<JsonElement> Set(int focus, bool? restart)
        {
            object body = restart is { } r
                ? new { focusMinutes = focus, shortBreakMinutes = 5, longBreakMinutes = 15, roundsPerSet = 4, weeklyGoalMinutes = 0, restartPhase = r }
                : new { focusMinutes = focus, shortBreakMinutes = 5, longBreakMinutes = 15, roundsPerSet = 4, weeklyGoalMinutes = 0 };
            var (status, _) = await server.CallAsync(user, HttpMethod.Put, $"{room}/settings", body);
            Equal(true, status is 200 or 204, $"ayar yanıtı {status}");
            return (await server.CallAsync(user, HttpMethod.Get, $"{room}")).Body;
        }
        static int Left(JsonElement s) => s.GetProperty("secondsLeft").GetInt32();
        // Eski sürümler alanı göndermez; onlarda süren tur bozulmamalı.
        var state = await Set(50, null);
        Equal(true, Left(state) is > 880 and <= 900, $"dokunulmayan tur {Left(state)}");
        state = await Set(40, true);
        Equal(true, Left(state) is > 2380 and <= 2400, $"süren tur {Left(state)}");
        Equal(1, state.GetProperty("round").GetInt32(), "tur sayısı");
        Equal(true, state.GetProperty("groupSeconds").GetInt32() is >= 600 and < 620, "çalışılan süre bir kez sayılır");
        await server.CallAsync(user, HttpMethod.Post, $"{room}/pause");
        state = await Set(30, true);
        Equal(1800, Left(state), "duraklatılmış tur");
        Equal(true, state.GetProperty("paused").GetBoolean(), "duraklatılmış kalır");
        await server.CallAsync(user, HttpMethod.Post, $"{room}/stop");
        state = await Set(20, true);
        Equal("Idle", state.GetProperty("phase").GetString(), "duran sayaç kendiliğinden başlamaz");
    }

    public async Task Yanit_eski_alanlarini_korur()
    {
        var user = await server.UserAsync();
        var (_, state) = await server.CallAsync(user, HttpMethod.Get, $"{await server.RoomAsync(0, user)}");
        string[] old = ["conversationId", "phase", "round", "roundsPerSet", "stopAfterRound", "secondsLeft", "phaseSeconds", "paused",
            "focusMinutes", "shortBreakMinutes", "longBreakMinutes", "canManage", "isAdmin", "seated", "seats", "race", "groupSeconds",
            "weeklyGoalMinutes", "champion", "feed", "members"];
        Equal(string.Join(",", old.Concat(["levels", "lessons", "askGoal", "goalCardId", "dueCards", "music"])), string.Join(",", state.EnumerateObject().Select(p => p.Name)), "alanlar");
        Equal(1, Mine(state).GetProperty("level").GetInt32(), "yeni kullanıcı");
    }

    public async Task Gunluk_hedef_ucu_uye_olmayana_ve_gecersiz_degere_kapali()
    {
        var (user, stranger) = (await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, user);
        async Task<int> Put(User who, int minutes) => (await server.CallAsync(who, HttpMethod.Put, $"{room}/daily-goal", new { minutes })).Status;
        Equal(200, await Put(user, 50), "geçerli hedef");
        Equal(400, await Put(user, 5), "çok küçük hedef");
        Equal(400, await Put(user, 601), "çok büyük hedef");
        Equal(404, await Put(stranger, 50), "üye olmayan");
    }

    public async Task Hedef_ve_rozet_grup_arkadasina_gorunmez()
    {
        var (a, b) = (await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, a, b);
        await server.CallAsync(a, HttpMethod.Put, $"{room}/daily-goal", new { minutes = 50 });
        var (_, state) = await server.CallAsync(b, HttpMethod.Get, $"{room}");
        Equal(0, Mine(state).GetProperty("goalMinutes").GetInt32(), "b kendi hedefini görür");
        foreach (var member in state.GetProperty("levels").GetProperty("members").EnumerateArray())
            Equal("userId,level,streakDays", string.Join(",", member.EnumerateObject().Select(p => p.Name)), "üye alanları");
    }
}
