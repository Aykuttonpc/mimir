using System.Net;
using System.Security.Cryptography;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.Configuration;
using Microsoft.Extensions.Logging.Abstractions;
using Mimir.Api.Domain;
using Mimir.Api.Services.Photos;

namespace Mimir.Api.Tests;

/// <summary> Şifreli fotoğraf baytlarının sunucudaki ömrü (ADR-031). </summary>
public sealed class PhotoTests(TestServer server)
{
    private static void Check(bool ok, string message) { if (!ok) throw new CheckFailed(message); }

    private static async Task<Guid> Upload(Caller who, Guid message, byte[] data)
    {
        var sent = await who.UploadAsync($"api/photos/{who.Group}/{message}", data);
        Check(sent.Ok, $"yükleme reddedildi: {sent.Status} {sent.Body}");
        return (Guid)sent.Body!["id"]!;
    }

    private static async Task Announce(Caller who, Guid message)
    {
        var sent = await who.SendAsync(HttpMethod.Post, $"api/messages/{who.Group}", new { content = "foto", id = message });
        Check(sent.Ok, $"mesaj reddedildi: {sent.Status}");
    }

    private static async Task Take(Caller who, Guid message)
    {
        var pending = await who.SendAsync(HttpMethod.Get, "api/messages/pending");
        var seqs = pending.Body!.AsArray().Where(m => (Guid)m!["id"]! == message).Select(m => (long)m!["seq"]!).ToArray();
        Check(seqs.Length == 1, "mesaj kuyrukta yok");
        Check((await who.SendAsync(HttpMethod.Post, "api/messages/ack", new { seqs })).Ok, "alındı bildirilemedi");
    }

    private bool Stored(Guid id) => File.Exists(Path.Combine(server.PhotoDirectory, id.ToString("N")));

    public async Task Uye_ayni_baytlari_indirir_teslimde_dosya_silinir()
    {
        using var room = await server.RoomAsync(3, 0);
        var data = RandomNumberGenerator.GetBytes(PhotoStore.MaxBytes);
        var message = Guid.NewGuid();
        var id = await Upload(room[0], message, data);
        await Announce(room[0], message);
        Check(Stored(id), "dosya diskte yok");
        foreach (var member in room.People)
        {
            var (status, got) = await member.DownloadAsync($"api/photos/{id}");
            Check(status == HttpStatusCode.OK && got.AsSpan().SequenceEqual(data), "inen bayt yüklenenle aynı değil");
        }
        await Take(room[0], message);
        await Take(room[1], message);
        Check(Stored(id), "bekleyen üye varken dosya silindi");
        await Take(room[2], message);
        Check(!Stored(id), "herkes aldığı hâlde dosya duruyor");
        Check((await room[1].DownloadAsync($"api/photos/{id}")).Status == HttpStatusCode.NotFound, "silinen fotoğraf hâlâ iniyor");
        Check(await server.WithDbAsync(db => db.Photos.CountAsync(p => p.Id == id)) == 0, "kaydı kaldı");
    }

    public async Task Uye_olmayan_yukleyemez_indiremez()
    {
        using var room = await server.RoomAsync(2, 0);
        using var other = await server.RoomAsync(1, 0);
        var id = await Upload(room[0], Guid.NewGuid(), [1, 2, 3]);
        Check((await other[0].DownloadAsync($"api/photos/{id}")).Status == HttpStatusCode.NotFound, "üye olmayan indirdi");
        var upload = await other[0].UploadAsync($"api/photos/{room.Id}/{Guid.NewGuid()}", [1]);
        Check(upload.Status == HttpStatusCode.NotFound, "üye olmayan yükledi");

        await server.WithDbAsync(db => db.ConversationMembers.Where(m => m.ConversationId == room.Id && m.UserId == room[1].Id)
            .ExecuteUpdateAsync(s => s.SetProperty(m => m.LeftAt, DateTime.UtcNow)));
        Check((await room[1].DownloadAsync($"api/photos/{id}")).Status == HttpStatusCode.NotFound, "ayrılan üye indirdi");

        using var http = new HttpClient { BaseAddress = server.Url };
        http.DefaultRequestHeaders.Add("X-App-Version", "9.0.0");
        Check((await http.GetAsync($"api/photos/{id}")).StatusCode == HttpStatusCode.Unauthorized, "oturumsuz indirme");
    }

    public async Task Sinir_asilamaz()
    {
        using var room = await server.RoomAsync(1, 0);
        var path = $"api/photos/{room.Id}/";
        var big = await room[0].UploadAsync(path + Guid.NewGuid(), new byte[PhotoStore.MaxBytes + 1]);
        Check(big.Status == HttpStatusCode.RequestEntityTooLarge, $"büyük gövde: {big.Status}");
        Check((await room[0].UploadAsync(path + Guid.NewGuid(), [])).Status == HttpStatusCode.BadRequest, "boş gövde kabul edildi");
        var chunked = await room[0].UploadAsync(path + Guid.NewGuid(), [1, 2], chunked: true);
        Check(chunked.Status == HttpStatusCode.LengthRequired, $"boyu bildirilmeyen gövde: {chunked.Status}");

        await server.WithDbAsync(async db =>
        {
            db.Photos.Add(new Photo
            {
                Id = Guid.NewGuid(), ConversationId = room.Id, UploaderId = room[0].Id, MessageId = Guid.NewGuid(),
                Size = (int)PhotoStore.MaxWaitingBytes - 5,
            });
            return await db.SaveChangesAsync();
        });
        await Upload(room[0], Guid.NewGuid(), new byte[5]);
        var over = await room[0].UploadAsync(path + Guid.NewGuid(), new byte[1]);
        Check(over.Status == HttpStatusCode.TooManyRequests && (string?)over.Body?["error"] == "photo_quota", "kota aşıldı");
    }

    public async Task Hiz_siniri_kisi_basinadir()
    {
        using var room = await server.RoomAsync(2, 0);
        for (var i = 0; i < 20; i++) await Upload(room[0], Guid.NewGuid(), [1]);
        var late = await room[0].UploadAsync($"api/photos/{room.Id}/{Guid.NewGuid()}", [1]);
        Check(late.Status == HttpStatusCode.TooManyRequests, "hız sınırı yok");
        await Upload(room[1], Guid.NewGuid(), [1]);
    }

    public async Task Yeniden_yukleme_oncekinin_yerine_gecer()
    {
        using var room = await server.RoomAsync(1, 0);
        var message = Guid.NewGuid();
        var first = await Upload(room[0], message, [1]);
        var second = await Upload(room[0], message, [2]);
        Check(!Stored(first) && Stored(second), "eski dosya kaldı");
        await Announce(room[0], message);
        var late = await room[0].UploadAsync($"api/photos/{room.Id}/{message}", [3]);
        Check(late.Status == HttpStatusCode.Conflict && Stored(second), "gönderilmiş mesajın fotoğrafı değişti");
    }

    public async Task Mesaj_ya_da_grup_silinince_dosya_silinir()
    {
        using var room = await server.RoomAsync(2, 0);
        var message = Guid.NewGuid();
        var id = await Upload(room[0], message, [1]);
        await Announce(room[0], message);
        Check((await room[1].SendAsync(HttpMethod.Delete, $"api/messages/{message}")).Status == HttpStatusCode.Forbidden, "başkası sildi");
        Check(Stored(id), "yetkisiz silme dosyayı sildi");
        Check((await room[0].SendAsync(HttpMethod.Delete, $"api/messages/{message}")).Ok, "mesaj silinemedi");
        Check(!Stored(id), "silinen mesajın dosyası duruyor");

        var other = await Upload(room[0], Guid.NewGuid(), [1]);
        Check((await room[0].SendAsync(HttpMethod.Delete, $"api/conversations/{room.Id}")).Ok, "grup silinemedi");
        Check(!Stored(other), "silinen grubun dosyası duruyor");
    }

    public async Task Yetimler_temizlenir()
    {
        using var room = await server.RoomAsync(1, 0);
        var sent = Guid.NewGuid();
        var kept = await Upload(room[0], sent, [1]);
        await Announce(room[0], sent);
        var fresh = await Upload(room[0], Guid.NewGuid(), [1]);
        var orphan = await Upload(room[0], Guid.NewGuid(), [1]);
        await server.WithDbAsync(db => db.Photos.Where(p => p.Id == orphan || p.Id == kept)
            .ExecuteUpdateAsync(s => s.SetProperty(p => p.CreatedAt, DateTime.UtcNow.AddDays(-2))));

        string Place(string name, double hours)
        {
            var path = Path.Combine(server.PhotoDirectory, name);
            File.WriteAllText(path, "x");
            File.SetLastWriteTimeUtc(path, DateTime.UtcNow.AddHours(-hours));
            return path;
        }
        var unknown = Place(Guid.NewGuid().ToString("N"), 2);
        var half = Place(Guid.NewGuid().ToString("N") + ".part", 2);
        var writing = Place(Guid.NewGuid().ToString("N") + ".part", 0);
        var foreign = Place("baska-dosya.txt", 2);
        File.SetLastWriteTimeUtc(Path.Combine(server.PhotoDirectory, kept.ToString("N")), DateTime.UtcNow.AddDays(-2));

        await server.WithDbAsync(async db =>
        {
            await server.Service<PhotoStore>().SweepAsync(db, default);
            return 0;
        });
        Check(!Stored(orphan) && !File.Exists(unknown) && !File.Exists(half), "yetim dosya kaldı");
        Check(Stored(kept) && Stored(fresh) && File.Exists(writing) && File.Exists(foreign), "yetim olmayan silindi");
    }

    public Task Disk_dolarken_yer_yok_der()
    {
        var config = new ConfigurationBuilder().AddInMemoryCollection(new Dictionary<string, string?>
        {
            ["Photos:Directory"] = server.PhotoDirectory,
            ["Photos:MinFreeBytes"] = long.MaxValue.ToString(),
        }).Build();
        Check(!new PhotoStore(config, NullLogger<PhotoStore>.Instance).HasRoom(), "boş yer korunmuyor");
        Check(server.Service<PhotoStore>().HasRoom(), "yer varken reddediyor");
        return Task.CompletedTask;
    }
}
