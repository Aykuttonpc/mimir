using System.Text;
using Microsoft.Extensions.DependencyInjection;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Services.Profile;

namespace Mimir.Api.LevelTests;

/// <summary> Profil fotoğrafını kimin görebildiği ve içinden nelerin atıldığı. </summary>
public sealed class AvatarTests(TestServer server)
{
    private static void Check(bool ok, string message) { if (!ok) throw new CheckFailed(message); }

    private static byte[] Segment(byte marker, params byte[] body) =>
        [0xFF, marker, (byte)((body.Length + 2) >> 8), (byte)(body.Length + 2), .. body];

    private static byte[] Jpeg(int side = 256, string secret = "") =>
    [
        0xFF, 0xD8, .. Segment(0xE0, "JFIF\0"u8.ToArray()), .. Segment(0xE1, Encoding.ASCII.GetBytes("Exif" + secret)),
        .. Segment(0xFE, Encoding.ASCII.GetBytes(secret)),
        .. Segment(0xC0, 8, (byte)(side >> 8), (byte)side, (byte)(side >> 8), (byte)side, 1, 1, 0x11, 0),
        .. Segment(0xDA, 1, 1, 0, 0, 63, 0), 1, 2, 3, 0xFF, 0xD9, .. Encoding.ASCII.GetBytes(secret),
    ];

    private Task<(int Status, System.Text.Json.JsonElement Body)> Put(User user, byte[] jpeg) =>
        server.CallAsync(user, HttpMethod.Put, "api/avatars/me", new { jpeg });

    private async Task<bool> Sees(User viewer, User owner)
    {
        var list = (await server.CallAsync(viewer, HttpMethod.Get, "api/avatars")).Body;
        var listed = list.EnumerateArray().Any(a => a.GetProperty("userId").GetGuid() == owner.Id);
        var status = (await server.CallAsync(viewer, HttpMethod.Get, $"api/avatars/{owner.Id}")).Status;
        Check(listed == (status == 200), $"liste {listed}, resim {status}");
        return listed;
    }

    public async Task FotografiYalnizcaTanidiklarGorur()
    {
        User owner = await server.UserAsync(), friend = await server.UserAsync(), asked = await server.UserAsync(),
            mate = await server.UserAsync(), left = await server.UserAsync(), stranger = await server.UserAsync();
        await server.RoomAsync(0, mate, owner);
        var old = await server.RoomAsync(0, owner, left);
        await server.InScopeAsync(async s =>
        {
            var db = s.GetRequiredService<MimirDbContext>();
            db.Friendships.AddRange(
                new Friendship { RequesterId = friend.Id, AddresseeId = owner.Id, Status = FriendshipStatus.Accepted },
                new Friendship { RequesterId = asked.Id, AddresseeId = owner.Id, Status = FriendshipStatus.Pending });
            (await db.ConversationMembers.FindAsync(old, left.Id))!.LeftAt = DateTime.UtcNow;
            return await db.SaveChangesAsync();
        });
        Check((await Put(owner, Jpeg())).Status == 204, "yüklenmedi");
        Check(await Sees(owner, owner) && await Sees(friend, owner) && await Sees(mate, owner), "tanıdık göremedi");
        Check(!await Sees(asked, owner) && !await Sees(left, owner) && !await Sees(stranger, owner), "yabancı gördü");
    }

    public async Task FotografDegisirVeSilinir()
    {
        var user = await server.UserAsync();
        async Task<Guid> Version() => (await server.CallAsync(user, HttpMethod.Get, $"api/avatars/{user.Id}")).Body.GetProperty("version").GetGuid();
        await Put(user, Jpeg());
        var first = await Version();
        await Put(user, Jpeg(128));
        Check(await Version() != first, "sürüm değişmedi");
        Check((await server.CallAsync(user, HttpMethod.Delete, "api/avatars/me")).Status == 204 && !await Sees(user, user), "silinmedi");
    }

    public async Task KonumBilgisiSaklanmaz()
    {
        var user = await server.UserAsync();
        Check((await Put(user, Jpeg(256, "GIZLI-KONUM"))).Status == 204, "yüklenmedi");
        var stored = (await server.CallAsync(user, HttpMethod.Get, $"api/avatars/{user.Id}")).Body.GetProperty("jpeg").GetBytesFromBase64();
        Check(!Encoding.Latin1.GetString(stored).Contains("GIZLI") && stored[^1] == 0xD9, "üstveri kaldı");
    }

    public async Task BozukYaDaBuyukResimReddedilir()
    {
        var user = await server.UserAsync();
        byte[][] bad = [[], "<svg onload=x>"u8.ToArray(), Jpeg(513), Jpeg()[..30], [.. Jpeg(), .. new byte[AvatarImage.MaxBytes]]];
        for (var i = 0; i < bad.Length; i++) Check((await Put(user, bad[i])).Status == 400, $"{i}. örnek kabul edildi");
        // Kesik hiçbir önek sunucuyu düşürmez.
        for (var n = 0; n < Jpeg().Length; n++) Check(AvatarImage.Clean(Jpeg().AsSpan(0, n)) is null, $"{n} baytlık kesik resim kabul edildi");
    }
}
