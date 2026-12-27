using System.Diagnostics;
using System.Net;
using System.Text.Json.Nodes;
using Mimir.Api.Services.Calls;
using Mimir.Api.Services.Presence;

namespace Mimir.Api.Tests;

public sealed class CheckFailed(string message) : Exception(message);

/// <summary> Aramada sesi ya da görüntüyü bozabilecek sunucu durumları. Her sınama kendi kullanıcılarını kurar. </summary>
public sealed class CallTests(TestServer server)
{
    private const string Sealed = "mimir-e2ee:";
    public string Notes { get; private set; } = "";

    private void Note(string text) => Notes += " · " + text;
    private static void Check(bool ok, string message) { if (!ok) throw new CheckFailed(message); }
    private static string Payload(int length) => Sealed + new string('A', length - Sealed.Length);
    private static string Ms(TimeSpan t) => $"{t.TotalMilliseconds:0} ms";
    private static bool Has(JsonNode state, Guid user) => state["participants"]!.AsArray().Any(p => (Guid)p!["userId"]! == user);

    private static async Task<Room> InCall(Room room, int people)
    {
        foreach (var p in room.People.Take(people)) Check((await p.JoinAsync()).Ok, "katılım başarısız");
        await Task.Delay(150);
        room.People.ForEach(p => p.Forget());
        return room;
    }

    // ───── Liste ─────

    /// <summary> İstemci listede olmayanın bağlantısını keser: yeni listeden sonra eskisi gelirse ses kopar. </summary>
    public async Task Liste_sirasi_bozulmaz()
    {
        int backwards = 0, stale = 0, seen = 0;
        var rooms = new List<Room>();
        for (var i = 0; i < 5; i++) rooms.Add(await server.RoomAsync(8));
        PausingLifetime.Pausing = true;
        for (var round = 0; round < 6; round++)
        {
            await Task.WhenAll(rooms.SelectMany(r => r.People).Select(p => p.JoinAsync()));
            await Task.Delay(300);
            foreach (var p in rooms.SelectMany(r => r.People))
            {
                var sizes = p.Events("GroupCallChanged").ConvertAll(e => e.Body["participants"]!.AsArray().Count);
                seen++;
                if (sizes.LastOrDefault() != 8) stale++;
                if (sizes.Zip(sizes.Skip(1)).Any(s => s.Second < s.First)) backwards++;
            }
            await Task.WhenAll(rooms.SelectMany(r => r.People).Select(p => p.LeaveAsync()));
            await Task.Delay(300);
            rooms.ForEach(r => r.People.ForEach(p => p.Forget()));
        }
        rooms.ForEach(r => r.Dispose());
        Note($"{seen} girişte listesi geriye giden {backwards}, sonu eski kalan {stale}");
        Check(stale == 0 && backwards == 0, "eski liste yenisinden sonra geldi");
    }

    public async Task Es_zamanli_giris_cikista_hayalet_kalmaz()
    {
        using var room = await server.RoomAsync(8);
        for (var round = 0; round < 20; round++)
        {
            await Task.WhenAll(room.People.Select(async p =>
            {
                p.Session = Guid.NewGuid();
                await p.JoinAsync();
                await p.JoinAsync();
                await p.LeaveAsync();
            }));
            Check((await room[0].StateAsync()).People.Count == 0, "herkes çıktı ama listede kalan var");
        }
    }

    public async Task Eski_oturumun_cikisi_yenisini_dusurmez()
    {
        using var room = await InCall(await server.RoomAsync(2), 2);
        var old = room[0].Session;
        room[0].Session = Guid.NewGuid();
        await room[0].JoinAsync();
        await room[0].LeaveAsync(old);
        var people = (await room[1].StateAsync()).People;
        Check(people.Count == 2, "geç gelen çıkış yeni oturumu düşürdü");
        Check(people.Exists(p => (Guid)p["sessionId"]! == room[0].Session), "listede yeni oturum yok");
        Check((await room[0].BeatAsync()).Ok, "yeni oturum yenilenemiyor");
        Check((await room[1].SignalAsync(room[0].Session, Payload(500))).Ok, "yeni oturuma sinyal taşınmadı");
    }

    /// <summary> Öteki cihazda açılan aramanın yerini aldığını istemci 404'ten anlar; yeniden başlatma bunu değiştirmemeli. </summary>
    public async Task Yerini_kaptiran_oturum_404_alir()
    {
        using var room = await InCall(await server.RoomAsync(2), 2);
        var (old, current) = (room[0].Session, Guid.NewGuid());
        room[0].Session = current;
        await room[0].JoinAsync();
        for (var round = 0; round < 2; round++)
        {
            room[0].Session = old;
            var beat = await room[0].BeatAsync();
            Check(beat.Status == HttpStatusCode.NotFound, "eski oturum hâlâ aramada sayılıyor");
            Check((string?)beat.Body?["error"] == "replaced", "yerini öteki cihazın aldığı söylenmedi");
            room[0].Session = current;
            Check((await room[0].BeatAsync()).Ok, "yeni oturum düştü");
            if (round > 0) break;
            await server.StopAsync();
            await server.StartAsync();
        }
        await room[0].LeaveAsync();
        var left = await room[0].BeatAsync();
        Check(left.Status == HttpStatusCode.NotFound && left.Body?["error"] is null, "aramadan çıkana yerinin alındığı söylendi");
    }

    // ───── Kamera ve ekran ─────

    public async Task Kamera_ve_ekran_siniri_yarista_asilmaz()
    {
        using var room = await InCall(await server.RoomAsync(8), 8);
        for (var round = 0; round < 25; round++)
        {
            var on = await Task.WhenAll(room.People.Select(p => p.BeatAsync(camera: true, screen: true)));
            var people = (await room[0].StateAsync()).People;
            Check(people.Count(p => (bool)p["camera"]!) == 4, "kamera sayısı dört değil");
            Check(people.Count(p => (bool)p["screen"]!) == 1, "ekran sayısı bir değil");
            await Task.WhenAll(room.People.Select(p => p.BeatAsync()));
        }
    }

    public async Task Sessizce_dusenin_yeri_bosalir()
    {
        using var room = await InCall(await server.RoomAsync(2), 2);
        Check((await room[0].BeatAsync(screen: true)).Ok, "ekran açılamadı");
        room[0].Drop();
        var clock = Stopwatch.StartNew();
        while (!(await room[1].BeatAsync(screen: true)).Ok)
        {
            Check(clock.Elapsed.TotalSeconds < 55, "ekran yeri boşalmadı");
            await Task.Delay(1000);
        }
        Note($"ekran yeri {clock.Elapsed.TotalSeconds:0} sn sonra boşaldı");
        var late = await room[0].BeatAsync();
        Check(late.Status == HttpStatusCode.NotFound && late.Body?["error"] is null, "süresi dolan yeniden katılamayacağını sanır");
    }

    // ───── Yavaş ya da erişilemeyen parçalar ─────

    public async Task Yavas_veritabani_kamerayi_geciktirmez()
    {
        using var room = await InCall(await server.RoomAsync(3), 3);
        server.Db.Delay = TimeSpan.FromMilliseconds(500);
        var on = await room[0].BeatAsync(camera: true);
        var seen = await room[1].WaitAsync("GroupCallChanged", 5);
        Note($"yanıt {Ms(on.Took)}");
        Check(on.Ok && seen is not null, "kamera açılmadı");
        Check(on.Took.TotalMilliseconds < 250, "kamera isteği veritabanını bekledi");
    }

    public async Task Veritabani_dururken_arama_surer()
    {
        using var room = await InCall(await server.RoomAsync(3), 3);
        server.Db.Blocked = true;
        var beat = room[0].BeatAsync(camera: true);
        Check(await Task.WhenAny(beat, Task.Delay(2000)) == beat && (await beat).Ok, "yenileme yanıtlanmadı");
        Check(await room[1].WaitAsync("GroupCallChanged", 1) is not null, "kameranın açıldığı duyurulmadı");
        await room[2].LeaveAsync().WaitAsync(TimeSpan.FromSeconds(2)).ContinueWith(_ => { });
        Check(await room[1].WaitAsync("GroupCallChanged", 1, s => !Has(s, room[2].Id)) is not null, "çıkan duyurulmadı");
    }

    /// <summary> Aynı aramadaki bir telefonun ağı çekilince ötekilerin sinyali beklememeli. </summary>
    public async Task Okumayan_alici_otekileri_bekletmez()
    {
        using var room = await InCall(await server.RoomAsync(4), 3);
        room[2].Stalled = true;
        var big = Payload(60_000);
        var flood = Enumerable.Range(0, 200).Select(_ => room[1].SignalAsync(room[2].Session, big)).ToArray();
        await Task.Delay(2000);
        var beat = room[0].BeatAsync(camera: true);
        var beatInTime = await Task.WhenAny(beat, Task.Delay(1500)) == beat;
        var join = room[3].JoinAsync();
        var joinInTime = await Task.WhenAny(join, Task.Delay(1500)) == join;
        var stuck = flood.Count(f => !f.IsCompleted);
        room[2].Drop();
        await Task.WhenAll(flood.Cast<Task>().Append(beat).Append(join).Select(t => t.ContinueWith(_ => { })));
        Note($"kamera {(beatInTime ? Ms((await beat).Took) : "takıldı")}, katılım {(joinInTime ? Ms((await join).Took) : "takıldı")}, bekleyen gönderim {stuck}");
        Check(beatInTime && joinInTime, "okumayan alıcı başkalarının isteğini tuttu");
    }

    public async Task Ilk_katilan_uyandirmayi_beklemez()
    {
        using var room = await server.RoomAsync(8);
        server.Push.Delay = TimeSpan.FromMilliseconds(400);
        var before = server.Push.Calls;
        var join = await room[0].JoinAsync();
        Note($"yanıt {Ms(join.Took)}");
        await Task.Delay(3500);
        Check(server.Push.Calls - before == 7, $"uyandırılan {server.Push.Calls - before}, beklenen 7");
        Check(join.Took.TotalMilliseconds < 300, "katılan herkesin uyandırılmasını bekledi");
    }

    // ───── Bağlantı kopması ve yeniden başlatma ─────

    public async Task Kopukken_gelen_sinyal_kaybolmaz()
    {
        using var room = await InCall(await server.RoomAsync(2), 2);
        room[1].Drop();
        await Task.Delay(500);
        var sent = await room[0].SignalAsync(room[1].Session, Payload(500));
        await Task.Delay(500);
        await room[1].ConnectAsync();
        var got = await room[1].WaitAsync("GroupCallSignal", 1);
        Note($"gönderene yanıt {(int)sent.Status}");
        Check(got is not null, "gönderen başarılı sandı, sinyal kayboldu");
        await Task.Delay(300);
        Check(room[1].Events("GroupCallSignal").Count == 1, "sinyal birden çok geldi");
    }

    public async Task Bekleyen_sinyal_yeni_oturuma_verilmez()
    {
        using var room = await InCall(await server.RoomAsync(2), 2);
        room[1].Drop();
        await Task.Delay(500);
        await room[0].SignalAsync(room[1].Session, Payload(500));
        room[1].Session = Guid.NewGuid();
        await room[1].JoinAsync();
        await room[1].ConnectAsync();
        Check(await room[1].WaitAsync("GroupCallSignal", 0.5) is null, "biten oturumun sinyali teslim edildi");
    }

    /// <summary> 404 alan istemci bütün bağlantılarını kapatıp baştan katılır; her dağıtımda ses kesilirdi. </summary>
    public async Task Sunucu_yeniden_baslarken_arama_surer()
    {
        using var room = await InCall(await server.RoomAsync(3), 3);
        Check((await room[0].BeatAsync(muted: true, screen: true)).Ok, "ekran açılamadı");
        await server.StopAsync();
        await server.StartAsync();
        var beat = await room[0].BeatAsync(muted: true, screen: true);
        Note($"ilk yenileme {(int)beat.Status}");
        Check(beat.Ok, "yeniden başlayan sunucu aramayı unuttu");
        Check(beat.People.Count == 3, $"listede {beat.People.Count} kişi var");
        Check((await room[1].BeatAsync(screen: true)).Status == HttpStatusCode.Conflict, "ekranın sahibi unutuldu");
        Check((await room[1].SignalAsync(room[0].Session, Payload(500))).Ok, "sinyal taşınmadı");
    }

    /// <summary> Her dağıtımdan sonra herkes aynı anda yeniden bağlanır. </summary>
    public async Task Yeniden_baslayinca_toplu_baglanti_dusmez()
    {
        var rooms = new List<Room>();
        for (var i = 0; i < 10; i++) rooms.Add(await server.RoomAsync(8, calling: 0));
        await server.StopAsync();
        await server.StartAsync();
        var clock = Stopwatch.StartNew();
        var results = await Task.WhenAll(rooms.SelectMany(r => r.People).Select(async p =>
        {
            try { await p.ConnectAsync(); return true; }
            catch (Exception e) when (e is InvalidOperationException or System.Net.WebSockets.WebSocketException) { return false; }
        }));
        Note($"80 bağlantıdan düşen {results.Count(ok => !ok)}, süre {Ms(clock.Elapsed)}");
        rooms.ForEach(r => r.Dispose());
        Check(results.All(ok => ok), "yeniden bağlananlar düşürüldü");
        Check(clock.Elapsed.TotalSeconds < 3, "yeniden bağlanma uzun sürdü");
    }

    public async Task Redis_yokken_acilan_sunucu_baglanti_kabul_eder()
    {
        await server.StopAsync();
        server.Redis.Blocked = true;
        await server.StartAsync();
        using var room = await server.RoomAsync(2, calling: 0);
        try
        {
            var connected = Task.WhenAll(room.People.Select(p => p.ConnectAsync()));
            Check(await Task.WhenAny(connected, Task.Delay(3000)) == connected && connected.IsCompletedSuccessfully, "Redis yokken bağlantı kurulamadı");
            Check((await room[0].JoinAsync()).Ok && (await room[1].JoinAsync()).Ok, "grup aramasına girilemedi");
        }
        finally
        {
            server.Redis.Blocked = false;
            await Task.Delay(6000);
        }
    }

    public async Task Cevrimici_sayaci_yarista_sasmaz()
    {
        await Task.Yield();
        int lost = 0, stuck = 0;
        for (var round = 0; round < 20_000; round++)
        {
            var presence = new PresenceTracker();
            var user = Guid.NewGuid();
            presence.TrackConnect(user);
            Parallel.Invoke(() => presence.TrackDisconnect(user), () => presence.TrackConnect(user));
            if (!presence.IsOnline(user)) lost++;
            presence.TrackDisconnect(user);
            if (presence.IsOnline(user)) stuck++;
        }
        Note($"20000 yenilenmede bağlıyken çevrimdışı görünen {lost}, takılı kalan {stuck}");
        Check(lost == 0 && stuck == 0, "çevrimiçi sayacı şaştı");
    }

    // ───── Üyelik ─────

    public async Task Cikarilan_uye_aramada_kalmaz()
    {
        var ghosts = 0;
        for (var round = 0; round < 25; round++)
        {
            server.Db.Reset();
            using var room = await server.RoomAsync(2);
            // Katılanın üyelik yanıtı yolda gecikirken çıkarma baştan sona işlenir.
            server.Db.Delay = TimeSpan.FromMilliseconds(300);
            var join = room[1].JoinAsync();
            await Task.Delay(round * 40);
            server.Db.Delay = TimeSpan.Zero;
            await Task.WhenAll(join, room[0].SendAsync(HttpMethod.Delete, $"api/conversations/{room.Id}/members/{room[1].Id}"));
            if ((await room[0].StateAsync()).People.Count > 0) ghosts++;
        }
        Note($"25 denemede aramada kalan {ghosts}");
        Check(ghosts == 0, "gruptan çıkarılan aramada kaldı");
    }

    // ───── Birebir arama ─────

    /// <summary> Bağlantı başına tek çağrı işlenir: uyandırma beklenirse arayanın ağ adresleri de bekler. </summary>
    public async Task Birebir_uyandirma_ag_adreslerini_bekletmez()
    {
        using var room = await server.RoomAsync(2);
        server.Push.Delay = TimeSpan.FromSeconds(2);
        var start = Stopwatch.GetTimestamp();
        var offer = room[0].InvokeAsync("OfferCall", room[1].Id.ToString(), Payload(4000));
        var ice = room[0].InvokeAsync("SendIceCandidate", room[1].Id.ToString(), Payload(300));
        var end = room[0].InvokeAsync("EndCall", room[1].Id.ToString());
        var rang = await room[1].WaitAsync("IncomingCall", 5);
        var address = await room[1].WaitAsync("IceCandidate", 5);
        var ended = await room[1].WaitAsync("CallEnded", 5);
        await Task.WhenAll(offer, ice, end);
        Check(rang is not null && address is not null && ended is not null, "olaylar gelmedi");
        Note($"çalma {Ms(Stopwatch.GetElapsedTime(start, rang!.At))}, ilk ağ adresi {Ms(Stopwatch.GetElapsedTime(start, address!.At))}");
        Check(Stopwatch.GetElapsedTime(start, address.At).TotalMilliseconds < 500, "ağ adresi uyandırma servisini bekledi");
        await Task.Delay(2200);
    }

    public async Task Redis_dururken_birebir_arama_kurulur()
    {
        using var room = await server.RoomAsync(2);
        server.Redis.Blocked = true;
        string a = room[0].Id.ToString(), b = room[1].Id.ToString();
        var start = Stopwatch.GetTimestamp();
        var offer = room[0].InvokeAsync("OfferCall", b, Payload(4000));
        var rang = await room[1].WaitAsync("IncomingCall", 8);
        var answer = room[1].InvokeAsync("AnswerCall", a, Payload(4000));
        var answered = await room[0].WaitAsync("CallAnswered", 8);
        var end = room[0].InvokeAsync("EndCall", b);
        var ended = await room[1].WaitAsync("CallEnded", 8);
        server.Redis.Blocked = false;
        await Task.WhenAll(offer, answer, end);
        string At(Event? e) => e is null ? "gelmedi" : Ms(Stopwatch.GetElapsedTime(start, e.At));
        Note($"çalma {At(rang)}, cevap {At(answered)}, bitiş {At(ended)}");
        Check(rang is not null && answered is not null && ended is not null, "Redis yanıtlamayınca olay taşınmadı");
    }

    public async Task Bekleyen_teklif_bitince_silinir()
    {
        using var room = await server.RoomAsync(3);
        string a = room[0].Id.ToString(), b = room[1].Id.ToString();
        await room[0].InvokeAsync("OfferCall", b, Payload(1000));
        Check((await room[1].SendAsync(HttpMethod.Get, "api/call/pending")).Status == HttpStatusCode.OK, "teklif beklemiyor");
        await room[2].InvokeAsync("EndCall", b);
        Check((await room[1].SendAsync(HttpMethod.Get, "api/call/pending")).Status == HttpStatusCode.OK, "başkası teklifi sildi");
        await room[0].InvokeAsync("EndCall", b);
        for (var i = 0; i < 50 && (await room[1].SendAsync(HttpMethod.Get, "api/call/pending")).Status == HttpStatusCode.OK; i++) await Task.Delay(20);
        Check((await room[1].SendAsync(HttpMethod.Get, "api/call/pending")).Status == HttpStatusCode.NoContent, "biten aramanın teklifi duruyor");
        await room[0].InvokeAsync("OfferCall", b, Payload(1000));
        Check(await room[1].InvokeAsync("AnswerCall", a, Payload(1000)) is null, "cevap verilemedi");
    }

    public async Task Arkadaslik_biterse_birebir_arama_kapanir()
    {
        using var room = await server.RoomAsync(2);
        string a = room[0].Id.ToString(), b = room[1].Id.ToString();
        await room[0].InvokeAsync("OfferCall", b, Payload(1000));
        await room[1].InvokeAsync("AnswerCall", a, Payload(1000));
        Check((await room[1].SendAsync(HttpMethod.Delete, $"api/friends/{a}")).Ok, "arkadaşlık bitirilemedi");
        await room[1].InvokeAsync("EndCall", a);
        Check(await room[0].WaitAsync("CallEnded", 1, e => (Guid)e["fromUserId"]! == room[1].Id) is not null, "karşı taraf aramanın bittiğini öğrenmedi");
    }

    // ───── Arkadaşı arama ─────

    private static List<string> Reasons(Caller p) => p.Events("CallSettled").ConvertAll(e => (string)e.Body["reason"]!);

    public async Task Birebir_arama_calar_ve_acilir()
    {
        using var pair = await server.RoomAsync(2, direct: true);
        var before = server.Push.Calls;
        Check((await pair[0].JoinAsync()).Ok, "arkadaş aranamadı");
        await Task.Delay(200);
        var ring = pair[1].Events("CallRinging");
        Check(ring.Count == 1 && (string?)ring[0].Body["callerUsername"] == pair[0].Name, "arananın cihazı çalmadı");
        Check(server.Push.Calls == before + 1, "uyuyan telefon uyandırılmadı");
        Check((await pair[1].RingingAsync()).Count == 1, "uyanan telefon arayanı göremiyor");
        Check((await pair[0].RingingAsync()).Count == 0, "arayanın kendisi çalıyor");
        await pair[0].JoinAsync();
        await Task.Delay(100);
        Check(pair[1].Events("CallRinging").Count == 1, "aynı oturum ikinci kez çaldırdı");

        Check((await pair[1].JoinAsync()).Body!["participants"]!.AsArray().Count == 2, "açınca iki kişi olmadı");
        await Task.Delay(100);
        Check(Reasons(pair[1]).SequenceEqual(["answered"]) && Reasons(pair[0]).Count == 0, "öteki cihazların susması bildirilmedi");
        Check((await pair[1].RingingAsync()).Count == 0, "açılan arama hâlâ çalıyor");
        Check((await pair[0].SignalAsync(pair[1].Session, Payload(500))).Ok, "birebir aramada sinyal taşınmadı");
    }

    /// <summary> Biri kapatınca öteki tek başına kalmaz; haberi kaçıran istemci de arkadaşını yeniden çaldırmaz. </summary>
    public async Task Birebir_arama_iki_tarafta_da_biter()
    {
        using var pair = await server.RoomAsync(2, direct: true);
        foreach (var (reason, act) in new (string, Func<Task>)[]
                 {
                     ("declined", () => pair[1].DeclineAsync()),
                     ("cancelled", () => pair[0].LeaveAsync()),
                     ("ended", async () => { await pair[1].JoinAsync(); await pair[1].LeaveAsync(); }),
                 })
        {
            pair[0].Session = Guid.NewGuid();
            pair[1].Session = Guid.NewGuid();
            await pair[0].JoinAsync();
            await act();
            await Task.Delay(150);
            Check(Reasons(pair[0]).LastOrDefault() == reason && Reasons(pair[1]).LastOrDefault() == reason, $"{reason} iki tarafa da gitmedi");
            Check((await pair[0].StateAsync()).People.Count == 0, $"{reason} sonrası aramada kalan var");
            pair.People.ForEach(p => p.Forget());
            var beat = await pair[0].BeatAsync();
            Check(beat.Status == HttpStatusCode.NotFound && (string?)beat.Body?["error"] == "ended", $"{reason} sonrası oturumun bittiği söylenmedi");
            Check(!(await pair[0].JoinAsync()).Ok, $"{reason} sonrası eski oturum yeniden girdi");
            await Task.Delay(100);
            Check(pair[1].Events("CallRinging").Count == 0, $"{reason} sonrası yeniden çaldı");
        }
    }

    public async Task Reddetme_yalniz_aranana_aciktir()
    {
        using var pair = await server.RoomAsync(2, direct: true);
        await pair[0].JoinAsync();
        await pair[0].DeclineAsync();
        Check((await pair[0].StateAsync()).People.Count == 1, "arayan kendi aramasını reddetti");
        await pair[1].JoinAsync();
        await pair[1].DeclineAsync();
        Check((await pair[0].StateAsync()).People.Count == 2, "açılmış arama reddedildi");
    }

    public async Task Arkadas_olmayan_aranamaz()
    {
        using var pair = await server.RoomAsync(2, direct: true);
        await pair[0].JoinAsync();
        await pair[1].JoinAsync();
        Check((await pair[1].UnfriendAsync(pair[0].Id)).Ok, "arkadaşlık bitirilemedi");
        Check(server.Service<GroupCallService>().Participants(pair.Id).Count == 0, "arkadaşlık bitince arama sürdü");
        pair[0].Session = Guid.NewGuid();
        pair[1].Forget();
        Check((await pair[0].JoinAsync()).Status == HttpStatusCode.NotFound, "arkadaş olmayan arandı");
        Check((await pair[0].StateAsync()).Status == HttpStatusCode.NotFound, "arkadaş olmayana arama gösterildi");
        await Task.Delay(100);
        Check(pair[1].Events("CallRinging").Count == 0, "arkadaş olmayanın araması çaldı");
    }

    public async Task Birebir_calma_yeniden_baslamayi_atlatir()
    {
        using var pair = await server.RoomAsync(2, direct: true);
        await pair[0].JoinAsync();
        await server.StopAsync();
        await server.StartAsync();
        Check((await pair[1].RingingAsync()).Count == 1, "yeniden başlayınca çalan arama kayboldu");
        await pair[1].JoinAsync();
        await pair[1].LeaveAsync();
        Check((await pair[0].BeatAsync()).Status == HttpStatusCode.NotFound, "yeniden başlayınca birebir olduğu unutuldu");
    }

    // ───── Sınırlar ─────

    /// <summary> Sekiz kişi birlikte girer; herkes yedi kişiyle teklif/cevap, durum ve görüntü boyutu değiştirir. </summary>
    public async Task Sekiz_kisilik_giris_sinira_takilmaz()
    {
        using var room = await InCall(await server.RoomAsync(8), 8);
        var statuses = await Task.WhenAll(
            from p in room.People from q in room.People where p != q
            from i in Enumerable.Range(0, 12) select p.SignalAsync(q.Session, Payload(2000)));
        var beats = await Task.WhenAll(from p in room.People from i in Enumerable.Range(0, 12) select p.BeatAsync(muted: i % 2 == 0));
        Note($"kişi başı {12 * 7} sinyal, 12 yenileme");
        Check(statuses.All(s => s.Ok) && beats.All(s => s.Ok), "gerçek kullanım sınıra takıldı");
    }

    public async Task Buyuk_baglanti_bilgisi_tasinir()
    {
        using var room = await InCall(await server.RoomAsync(2), 2);
        // Çekirdeğin en büyük bağlantı bilgisi 40.000 karakterdir; şifrelenince kabaca 53.500 olur.
        foreach (var size in new[] { 53_500, 64_000 })
        {
            Check((await room[0].SignalAsync(room[1].Session, Payload(size))).Ok, $"{size} karakter reddedildi");
            Check(await room[1].WaitAsync("GroupCallSignal", 2, e => ((string)e["payload"]!).Length == size) is not null, $"{size} karakter gelmedi");
            Check(await room[0].InvokeAsync("OfferCall", room[1].Id.ToString(), Payload(size)) is null, $"birebir {size} karakter reddedildi");
        }
        Check((await room[0].SignalAsync(room[1].Session, Payload(64_001))).Status == HttpStatusCode.BadRequest, "sınır aşıldı");
        Check((await room[0].SignalAsync(room[1].Session, "açık metin")).Status == HttpStatusCode.BadRequest, "şifresiz sinyal kabul edildi");
    }

    public async Task Aktarma_bilgisi_uzun_aramaya_yeter()
    {
        using var room = await server.RoomAsync(1);
        var reply = await room[0].SendAsync(HttpMethod.Get, "api/call/turn-credentials");
        var username = (string)reply.Body!["username"]!;
        var hours = ((long)reply.Body["expiresAt"]! - DateTimeOffset.UtcNow.ToUnixTimeSeconds()) / 3600.0;
        Note($"{hours:0.#} saat geçerli");
        var expected = Convert.ToBase64String(System.Security.Cryptography.HMACSHA1.HashData(
            System.Text.Encoding.UTF8.GetBytes(server.TurnSecret), System.Text.Encoding.UTF8.GetBytes(username)));
        Check((string)reply.Body["credential"]! == expected, "aktarma sunucusu bu parolayı kabul etmez");
        Check(username.StartsWith($"{(long)reply.Body["expiresAt"]!}:"), "süre kullanıcı adında değil");
        Check(hours > 8, "uzun aramada süresi dolar");
        Check(!username.Contains(room[0].Id.ToString()), "aktarma sunucusunun günlüğüne kullanıcı kimliği düşer");
    }
}
