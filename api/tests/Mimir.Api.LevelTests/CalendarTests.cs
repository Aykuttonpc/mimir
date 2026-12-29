using System.Text.Json;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Mimir.Api.Data;

namespace Mimir.Api.LevelTests;

// Oturum takvimi (docs/adr/037)
public partial class LevelTests
{
    private static List<JsonElement> Sessions(JsonElement calendar) => calendar.GetProperty("sessions").EnumerateArray().ToList();
    private static long In(TimeSpan span) => DateTimeOffset.UtcNow.Add(span).ToUnixTimeMilliseconds();

    public async Task Takvime_birden_cok_oturum_konur()
    {
        var (ali, ece, yabanci) = (await server.UserAsync(), await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, ali, ece);
        await Ok(ali, HttpMethod.Post, $"{room}/calendar", new { atMs = In(TimeSpan.FromDays(2)), rounds = 4 });
        var list = Sessions(await Ok(ali, HttpMethod.Post, $"{room}/calendar", new { atMs = In(TimeSpan.FromDays(1)), rounds = 2 }));
        Equal("2,4", string.Join(",", list.Select(s => s.GetProperty("rounds").GetInt32())), "yakın olan önce");
        Equal(true, list[0].GetProperty("mine").GetBoolean(), "ekleyen katılır");

        var first = Id(list[0]);
        Equal(403, (await server.CallAsync(ece, HttpMethod.Post, $"{room}/calendar", new { atMs = In(TimeSpan.FromDays(1)), rounds = 2 })).Item1, "yönetmeyen ekleyemez");
        Equal(403, (await server.CallAsync(ece, HttpMethod.Delete, $"{room}/calendar/{first}")).Item1, "yönetmeyen silemez");
        Equal(404, (await server.CallAsync(yabanci, HttpMethod.Get, $"{room}/calendar")).Item1, "üye olmayan göremez");
        await Refused(400, "invalid_time", ali, HttpMethod.Post, $"{room}/calendar", new { atMs = In(TimeSpan.FromDays(-1)), rounds = 2 });

        list = Sessions(await Ok(ece, HttpMethod.Put, $"{room}/calendar/{first}/vote", new { joining = true }));
        Equal(2, list[0].GetProperty("joining").GetArrayLength(), "üye katılır");
        list = Sessions(await Ok(ece, HttpMethod.Put, $"{room}/calendar/{first}/vote", new { joining = false }));
        Equal(1, list[0].GetProperty("joining").GetArrayLength(), "üye vazgeçer");

        var other = await server.RoomAsync(0, yabanci);
        await Refused(404, "session_gone", yabanci, HttpMethod.Delete, $"{other}/calendar/{first}");
        Equal(1, Sessions(await Ok(ali, HttpMethod.Delete, $"{room}/calendar/{first}")).Count, "silinen gider");
    }

    public async Task Takvim_sayaci_kendiliginden_baslatmaz()
    {
        var ali = await server.UserAsync();
        var room = await server.RoomAsync(0, ali);
        await Ok(ali, HttpMethod.Post, $"{room}/seat");
        var id = Id(Sessions(await Ok(ali, HttpMethod.Post, $"{room}/calendar", new { atMs = In(TimeSpan.FromSeconds(1)), rounds = 3 }))[0]);
        await Task.Delay(TimeSpan.FromSeconds(4));
        Equal("Idle", (await Look(room, ali)).GetProperty("phase").GetString(), "saati gelen oturum sayacı başlatmaz");
        await Ok(ali, HttpMethod.Post, $"{room}/calendar/{id}/start");
        var state = await Look(room, ali);
        Equal("Focus", state.GetProperty("phase").GetString(), "yönetici başlatır");
        Equal(3, state.GetProperty("stopAfterRound").GetInt32(), "tur sayısı takvimden gelir");
        await Refused(400, "timer_running", ali, HttpMethod.Post, $"{room}/calendar/{id}/start");
    }

    public async Task Muzigi_her_uye_acar_kapatir()
    {
        var (ali, ece, yabanci) = (await server.UserAsync(), await server.UserAsync(), await server.UserAsync());
        var room = await server.RoomAsync(0, ali, ece);
        Task<JsonElement> Play(Mimir.Api.Domain.User who, string action, string? videoId = null, int seconds = 0) => Ok(who, HttpMethod.Put, $"{room}/music", new { action, videoId, seconds });
        await Refused(400, "no_music", ali, HttpMethod.Put, $"{room}/music", new { action = "pause" });
        await Refused(400, "invalid_video", ali, HttpMethod.Put, $"{room}/music", new { action = "play" });
        Equal(400, (await server.CallAsync(ali, HttpMethod.Put, $"{room}/music", new { action = "play", videoId = "x/../y?z=12" })).Item1, "kimlik biçimi denetlenir");
        Equal(404, (await server.CallAsync(yabanci, HttpMethod.Put, $"{room}/music", new { action = "stop" })).Item1, "üye olmayan karışamaz");

        await Play(ece, "play", "jfKfPfyJRdk", 30);
        await Task.Delay(1100);
        var music = (await Look(room, ali)).GetProperty("music");
        Equal(true, music.GetProperty("positionMs").GetInt64() is >= 31000 and < 40000, "konum ilerler");
        var held = (await Play(ali, "pause")).GetProperty("music").GetProperty("positionMs").GetInt64();
        await Task.Delay(300);
        Equal(held, (await Look(room, ece)).GetProperty("music").GetProperty("positionMs").GetInt64(), "duraklayınca konum durur");
        Equal(JsonValueKind.Null, (await Play(ali, "stop")).GetProperty("music").ValueKind, "başkasının açtığını kapatabilir");
    }
}
