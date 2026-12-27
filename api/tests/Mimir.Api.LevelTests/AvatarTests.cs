using System.Security.Cryptography;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Mimir.Api.Contracts;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.LevelTests;

/// <summary> Şifreli profil fotoğrafını ve anahtarını kimin alabildiği. </summary>
public sealed class AvatarTests(TestServer server)
{
    private static readonly byte[] Sealed = [1, 2, 3, 4];

    private static void Check(bool ok, string message) { if (!ok) throw new CheckFailed(message); }

    private async Task<Guid> SetAsync(User user, byte[]? data = null)
    {
        var version = Guid.NewGuid();
        var status = (await server.CallAsync(user, HttpMethod.Put, "api/avatars/me", new { version, data = data ?? Sealed })).Status;
        Check(status == 204, $"yüklenmedi: {status}");
        return version;
    }

    private Task<Guid> DeviceAsync(User user, bool signed = true) => server.InScopeAsync(async s =>
    {
        var db = s.GetRequiredService<MimirDbContext>();
        string Key() => Convert.ToBase64String(RandomNumberGenerator.GetBytes(32));
        var device = new CryptoDevice { UserId = user.Id, Curve25519Key = Key(), Ed25519Key = Key(), Signature = signed ? "imza" : null };
        db.CryptoDevices.Add(device);
        await db.SaveChangesAsync();
        return device.Id;
    });

    private Task BefriendAsync(User a, User b, FriendshipStatus status = FriendshipStatus.Accepted) => server.InScopeAsync(async s =>
    {
        var db = s.GetRequiredService<MimirDbContext>();
        db.Friendships.Add(new Friendship { RequesterId = a.Id, AddresseeId = b.Id, Status = status });
        return await db.SaveChangesAsync();
    });

    private async Task<int> ShareAsync(User owner, Guid version, params Guid[] devices) =>
        (await server.CallAsync(owner, HttpMethod.Put, "api/avatars/me/keys",
            new { version, keys = devices.Select(d => new { deviceId = d, content = "mimir-e2ee:2:" + d }) })).Status;

    private async Task<string?> KeyAsync(User viewer, User owner, Guid? device)
    {
        var list = (await server.CallAsync(viewer, HttpMethod.Get, "api/avatars", device: device)).Body;
        return list.EnumerateArray().Where(a => a.GetProperty("userId").GetGuid() == owner.Id)
            .Select(a => a.GetProperty("key").GetString()).FirstOrDefault();
    }

    private async Task<Guid[]> MissingAsync(User owner, Guid? device = null) =>
        [.. (await server.CallAsync(owner, HttpMethod.Get, "api/avatars/me/missing", device: device)).Body
            .GetProperty("devices").EnumerateArray().Select(d => d.GetProperty("deviceId").GetGuid())];

    private async Task<bool> Sees(User viewer, User owner)
    {
        var list = (await server.CallAsync(viewer, HttpMethod.Get, "api/avatars")).Body;
        var listed = list.EnumerateArray().Any(a => a.GetProperty("userId").GetGuid() == owner.Id);
        var status = (await server.CallAsync(viewer, HttpMethod.Get, $"api/avatars/{owner.Id}")).Status;
        Check(listed == (status == 200), $"liste {listed}, resim {status}");
        return listed;
    }

    public async Task FotografiYalnizcaArkadaslarAlir()
    {
        User owner = await server.UserAsync(), friend = await server.UserAsync(), asked = await server.UserAsync(),
            mate = await server.UserAsync(), stranger = await server.UserAsync();
        await server.RoomAsync(0, mate, owner);
        await BefriendAsync(friend, owner);
        await BefriendAsync(asked, owner, FriendshipStatus.Pending);
        await SetAsync(owner);
        Check(await Sees(owner, owner) && await Sees(friend, owner), "arkadaş alamadı");
        Check(!await Sees(asked, owner) && !await Sees(mate, owner) && !await Sees(stranger, owner), "arkadaş olmayan aldı");
    }

    public async Task AnahtarYalnizcaKendiCihazinaVerilir()
    {
        User owner = await server.UserAsync(), friend = await server.UserAsync(), other = await server.UserAsync(), stranger = await server.UserAsync();
        await BefriendAsync(owner, friend);
        await BefriendAsync(other, owner);
        Guid first = await DeviceAsync(owner), second = await DeviceAsync(owner), theirs = await DeviceAsync(friend),
            others = await DeviceAsync(other), foreign = await DeviceAsync(stranger);
        await DeviceAsync(friend, signed: false);
        var version = await SetAsync(owner);
        Check((await MissingAsync(owner, first)).ToHashSet().SetEquals([second, theirs, others]), "eksik cihaz listesi yanlış");

        Check(await ShareAsync(owner, version, theirs, foreign) == 204, "anahtar yazılmadı");
        Check(await KeyAsync(friend, owner, theirs) == "mimir-e2ee:2:" + theirs, "arkadaş anahtarını alamadı");
        // Başkasının cihaz kimliğini söylemek onun anahtarını getirmez.
        Check(await KeyAsync(other, owner, theirs) is null && await KeyAsync(friend, owner, null) is null, "anahtar başkasına verildi");
        var leaked = await server.InScopeAsync(s => s.GetRequiredService<MimirDbContext>().AvatarKeys.AnyAsync(k => k.DeviceId == foreign));
        Check(!leaked, "arkadaş olmayan cihaza anahtar yazıldı");
        Check((await MissingAsync(owner, first)).ToHashSet().SetEquals([second, others]), "anahtar alan cihaz hâlâ eksik");

        await server.CallAsync(other, HttpMethod.Delete, $"api/avatars/{owner.Id}/key", device: theirs);
        Check(await KeyAsync(friend, owner, theirs) is not null, "başkası anahtarı sildi");
        await server.CallAsync(friend, HttpMethod.Delete, $"api/avatars/{owner.Id}/key", device: theirs);
        Check((await MissingAsync(owner, first)).Contains(theirs), "bırakılan anahtar yeniden istenmedi");
    }

    public async Task YeniFotografEskiAnahtarlariSiler()
    {
        User owner = await server.UserAsync(), friend = await server.UserAsync();
        await BefriendAsync(owner, friend);
        var device = await DeviceAsync(friend);
        var old = await SetAsync(owner);
        await ShareAsync(owner, old, device);
        var now = await SetAsync(owner, [9]);
        Check(await KeyAsync(friend, owner, device) is null, "eski anahtar kaldı");
        Check(await ShareAsync(owner, old, device) == 409, "eski sürümün anahtarı kabul edildi");
        Check(await ShareAsync(owner, now, device) == 204, "yeni anahtar yazılmadı");
        Check((await server.CallAsync(owner, HttpMethod.Delete, "api/avatars/me")).Status == 204 && !await Sees(owner, owner), "silinmedi");
        Check(await ShareAsync(owner, now, device) == 409, "silinen fotoğrafa anahtar yazıldı");
        var left = await server.InScopeAsync(s => s.GetRequiredService<MimirDbContext>().AvatarKeys.AnyAsync(k => k.OwnerId == owner.Id));
        Check(!left, "silinen fotoğrafın anahtarı kaldı");
    }

    public async Task BozukIstekReddedilir()
    {
        var user = await server.UserAsync();
        async Task<int> Put(Guid version, byte[] data) => (await server.CallAsync(user, HttpMethod.Put, "api/avatars/me", new { version, data })).Status;
        Check(await Put(Guid.NewGuid(), []) == 400 && await Put(Guid.Empty, Sealed) == 400
            && await Put(Guid.NewGuid(), new byte[AvatarLimits.MaxData + 1]) == 400, "bozuk fotoğraf kabul edildi");
        var version = await SetAsync(user, new byte[AvatarLimits.MaxData]);
        async Task<int> Keys(string content) => (await server.CallAsync(user, HttpMethod.Put, "api/avatars/me/keys",
            new { version, keys = new[] { new { deviceId = Guid.NewGuid(), content } } })).Status;
        Check(await Keys("acik anahtar") == 400 && await Keys("mimir-e2ee:2:" + new string('a', AvatarLimits.MaxKey)) == 400, "bozuk anahtar kabul edildi");
    }
}
