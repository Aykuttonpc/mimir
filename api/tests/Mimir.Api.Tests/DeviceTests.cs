using System.Net;
using System.Net.Http.Json;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json.Nodes;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Domain;
using Mimir.Api.Services.Security;
using Org.BouncyCastle.Math.EC.Rfc8032;

namespace Mimir.Api.Tests;

/// <summary> Kaldırılan cihaz geri dönemez, oturumu da kapanır (ADR-024). </summary>
public sealed class DeviceTests(TestServer server)
{
    private static int _address = 10;
    private readonly AdminTests _accounts = new(server);

    private static void Check(bool ok, string message) { if (!ok) throw new CheckFailed(message); }
    private static string Text(byte[] bytes) => Convert.ToBase64String(bytes).TrimEnd('=');

    private sealed class Phone(HttpClient http, User user) : IDisposable
    {
        private readonly byte[] _secret = RandomNumberGenerator.GetBytes(32);
        public string Curve { get; set; } = Text(RandomNumberGenerator.GetBytes(32));
        public HttpClient Http => http;
        public string Access = "", Refresh = "";
        public Guid Device;

        public string Ed
        {
            get
            {
                var key = new byte[Ed25519.PublicKeySize];
                Ed25519.GeneratePublicKey(_secret, 0, key, 0);
                return Text(key);
            }
        }

        public string Sign(string message)
        {
            var (bytes, signature) = (Encoding.UTF8.GetBytes(message), new byte[Ed25519.SignatureSize]);
            Ed25519.Sign(_secret, 0, bytes, 0, bytes.Length, signature, 0);
            return Text(signature);
        }

        public void Use(string access)
        {
            Access = access;
            http.DefaultRequestHeaders.Authorization = new("Bearer", access);
        }

        public async Task LoginAsync()
        {
            http.DefaultRequestHeaders.Authorization = null;
            var answer = await AdminTests.Login(http, user);
            Check(answer.IsSuccessStatusCode, $"giriş: {answer.StatusCode}");
            Take((await answer.Content.ReadFromJsonAsync<JsonNode>())!);
        }

        private void Take(JsonNode auth)
        {
            Refresh = auth["refreshToken"]!.GetValue<string>();
            Use(auth["accessToken"]!.GetValue<string>());
        }

        public async Task<(HttpStatusCode Status, string Error)> RefreshAsync(string? token = null)
        {
            var answer = await http.PostAsJsonAsync("api/auth/refresh", new { refreshToken = token ?? Refresh });
            var body = (await answer.Content.ReadFromJsonAsync<JsonNode>())!;
            if (answer.IsSuccessStatusCode) Take(body);
            return (answer.StatusCode, body["error"]?.GetValue<string>() ?? "");
        }

        public async Task<(HttpStatusCode Status, string Error)> RegisterAsync()
        {
            var answer = await http.PostAsJsonAsync("api/keys/devices", new
            {
                curve25519 = Curve, ed25519 = Ed, label = "Sınama", signature = Sign($"mimir-device:{user.Id}:{Curve}"),
            });
            var body = JsonNode.Parse(await answer.Content.ReadAsStringAsync() is { Length: > 0 } text ? text : "{}")!;
            if (answer.IsSuccessStatusCode) Device = body["deviceId"]!.GetValue<Guid>();
            return (answer.StatusCode, body["error"]?.GetValue<string>() ?? "");
        }

        public async Task<HttpStatusCode> RemoveAsync(Guid device) =>
            (await http.DeleteAsync($"api/keys/devices/{device}")).StatusCode;

        public async Task<HttpStatusCode> ApproveAsync(Phone other) =>
            (await http.PostAsJsonAsync($"api/keys/devices/{other.Device}/approval", new
            {
                ed25519 = Ed, signature = Sign($"mimir-approve:{user.Id}:{other.Curve}:{other.Ed}"),
            })).StatusCode;

        public async Task<(HttpStatusCode Status, string Body)> AskAsync()
        {
            var answer = await http.GetAsync("api/keys/devices");
            return (answer.StatusCode, await answer.Content.ReadAsStringAsync());
        }

        public void Dispose() => http.Dispose();
    }

    // Giriş sınırı adres başınadır; her telefon ayrı adresten gelir.
    private Phone Open(User user) => new(_accounts.From($"127.0.3.{Interlocked.Increment(ref _address)}"), user);

    private async Task<Phone> SignedInAsync(User user)
    {
        var phone = Open(user);
        await phone.LoginAsync();
        var (status, error) = await phone.RegisterAsync();
        Check(status == HttpStatusCode.OK, $"cihaz kaydı: {status} {error}");
        return phone;
    }

    public async Task Kaldirilan_cihaz_geri_donemez()
    {
        var user = await _accounts.UserAsync(false);
        using var pc = await SignedInAsync(user);
        using var lost = await SignedInAsync(user);
        using var hub = new Caller(server.Url, Guid.NewGuid(), user.Id, user.Username, lost.Access);
        await hub.ConnectAsync();
        using var mine = new Caller(server.Url, Guid.NewGuid(), user.Id, user.Username, pc.Access);
        await mine.ConnectAsync();
        await server.WithDbAsync(async db =>
        {
            var session = await db.UserSessions.SingleAsync(s => s.DeviceKey == lost.Curve);
            db.UserDeviceTokens.Add(new UserDeviceToken { UserId = user.Id, FcmToken = "sinama-" + user.Id, SessionId = session.Id });
            return await db.SaveChangesAsync();
        });

        Check(await pc.RemoveAsync(lost.Device) == HttpStatusCode.NoContent, "kaldırılamadı");

        var (status, body) = await lost.AskAsync();
        Check(status == HttpStatusCode.Unauthorized && body.Contains("device_removed"), $"eldeki belirteç: {status} {body}");
        Check(await lost.RefreshAsync() is (HttpStatusCode.Unauthorized, "device_removed"), "yenileme geçti");
        var alive = true;
        for (var i = 0; i < 20 && alive; i++)
        {
            try { alive = await hub.InvokeAsync("Typing", "yok", false).WaitAsync(TimeSpan.FromSeconds(3)) is null; await Task.Delay(100); }
            catch (Exception e) { alive = e is TimeoutException; }
        }
        Check(!alive, "açık bağlantı düşmedi");
        try { await hub.ConnectAsync(); alive = true; } catch (Exception) { }
        Check(!alive, "kaldırılan cihaz yeniden bağlandı");
        Check(await mine.InvokeAsync("Typing", "yok", false) is null, "kaldıranın bağlantısı düştü");
        Check(await server.WithDbAsync(db => db.UserDeviceTokens.CountAsync(t => t.UserId == user.Id)) == 0, "bildirim adresi duruyor");

        // Parolayı bilse bile aynı anahtarla, ya da anahtarın yalnızca yarısını değiştirerek dönemez.
        await lost.LoginAsync();
        Check(await lost.RegisterAsync() is (HttpStatusCode.Gone, "device_removed"), "aynı anahtar kabul edildi");
        Check((await lost.AskAsync()).Status == HttpStatusCode.Unauthorized, "geri çevrilen oturum açık kaldı");
        await lost.LoginAsync();
        var old = lost.Curve;
        lost.Curve = Text(RandomNumberGenerator.GetBytes(32));
        Check((await lost.RegisterAsync()).Status == HttpStatusCode.Gone, "imza anahtarı yeni kimlikle döndü");
        lost.Curve = old;

        // Kapatılmış oturumun yinelenen denemeleri hesabın öbür cihazını düşürmez.
        Check((await pc.AskAsync()).Status == HttpStatusCode.OK, "öbür cihaz da kapandı");
        Check((await pc.RefreshAsync()).Status == HttpStatusCode.OK, "öbür cihazın yenilemesi iptal oldu");
    }

    public async Task Cikis_yapan_yeni_anahtarla_girer_ve_sinira_takilmaz()
    {
        var user = await _accounts.UserAsync(false);
        using var pc = await SignedInAsync(user);
        // Sınır 10 cihaz; kaldırılanlar sayılsaydı on birinci giriş geri çevrilirdi.
        for (var i = 0; i < 12; i++)
        {
            using var phone = await SignedInAsync(user);
            Check(await phone.RemoveAsync(phone.Device) == HttpStatusCode.NoContent, "kendini kaldıramadı");
            var (status, body) = await phone.AskAsync();
            Check(status == HttpStatusCode.Unauthorized && body.Contains("signed_out"), $"çıkış kaldırılma sayıldı: {body}");
        }
        Check((await pc.AskAsync()).Status == HttpStatusCode.OK, "öbür cihazın oturumu kapandı");
    }

    public async Task Kaldirma_ve_kayit_yarisi_gecilemez()
    {
        for (var round = 0; round < 12; round++)
        {
            var user = await _accounts.UserAsync(false);
            using var pc = await SignedInAsync(user);
            using var lost = await SignedInAsync(user);
            await Task.WhenAll(
                Task.Run(() => pc.RemoveAsync(lost.Device)),
                Task.Run(lost.RegisterAsync), Task.Run(lost.RegisterAsync), Task.Run(() => lost.RefreshAsync()));
            Check(await server.WithDbAsync(db => db.CryptoDevices.CountAsync(d => d.UserId == user.Id)) == 1, "cihaz yarışta geri geldi");
            Check((await lost.AskAsync()).Status == HttpStatusCode.Unauthorized, "yarıştan açık oturum çıktı");
            Check((await lost.RefreshAsync()).Status == HttpStatusCode.Unauthorized, "yarıştan geçerli yenileme çıktı");
        }
    }

    public async Task Bagsiz_eski_oturum_surer_ve_ilk_kayitta_baglanir()
    {
        var user = await _accounts.UserAsync(false);
        using var pc = await SignedInAsync(user);
        using var old = Open(user);
        const string refresh = "eski-surumun-yenileme-belirteci-";
        await server.WithDbAsync(db =>
        {
            db.RefreshTokens.Add(new RefreshToken
            {
                UserId = user.Id, TokenHash = server.Service<TokenGenerator>().Sha256Hex(refresh + user.Id),
                ExpiresAt = DateTime.UtcNow.AddDays(1),
            });
            return db.SaveChangesAsync();
        });
        old.Use(server.Service<IJwtService>().IssueAccessToken(user).Value);
        Check((await old.AskAsync()).Status == HttpStatusCode.OK, "eski belirteç geri çevrildi");
        Check((await old.RegisterAsync()).Status == HttpStatusCode.OK, "eski oturum cihazını kaydedemedi");
        Check((await old.RefreshAsync(refresh + user.Id)).Status == HttpStatusCode.OK, "eski yenileme geri çevrildi");
        Check((await old.RegisterAsync()).Status == HttpStatusCode.OK, "yenilenen oturum cihazını bildiremedi");
        Check(await pc.RemoveAsync(old.Device) == HttpStatusCode.NoContent, "kaldırılamadı");
        Check((await old.AskAsync()).Status == HttpStatusCode.Unauthorized, "bağlanan eski oturum kapanmadı");
    }

    public async Task Eski_cihazin_onayini_yenisi_ezmez()
    {
        var user = await _accounts.UserAsync(false);
        using var first = await SignedInAsync(user);
        using var second = await SignedInAsync(user);
        using var third = await SignedInAsync(user);
        Task<string?> By(Phone p) => server.WithDbAsync(db => db.CryptoDevices.Where(d => d.Id == p.Device).Select(d => d.ApprovedByEd25519).SingleAsync());
        Check(await first.ApproveAsync(second) == HttpStatusCode.NoContent, "onaylanamadı");
        Check(await third.ApproveAsync(second) == HttpStatusCode.NoContent, "yeni cihaz eskisini onaylayamadı");
        Check(await By(second) == first.Ed, "yerleşik onay ezildi");
        Check(await first.RemoveAsync(first.Device) == HttpStatusCode.NoContent, "kaldırılamadı");
        Check(await third.ApproveAsync(second) == HttpStatusCode.NoContent, "yeniden onaylanamadı");
        Check(await By(second) == third.Ed, "onaylayanı kalmayan cihaz yeniden onaylanamadı");
    }

    public async Task Askiya_alinan_ve_parolasi_degisen_hesabin_acik_oturumu_kapanir()
    {
        var admin = await _accounts.UserAsync(true);
        using var office = _accounts.From(AdminTests.Vpn);
        office.DefaultRequestHeaders.Authorization = new("Bearer", server.Service<IJwtService>().IssueAccessToken(admin).Value);

        foreach (var suspend in new[] { true, false })
        {
            var user = await _accounts.UserAsync(false);
            using var phone = await SignedInAsync(user);
            using var other = await SignedInAsync(user);
            using var hub = new Caller(server.Url, Guid.NewGuid(), user.Id, user.Username, other.Access);
            await hub.ConnectAsync();
            var answer = suspend
                ? await office.PostAsJsonAsync($"api/admin/users/{user.Id}/approve", new { decision = "suspend" })
                : await phone.Http.PostAsJsonAsync("api/auth/change-password", new { currentPassword = AdminTests.Password, newPassword = "yeni-sinama-parolasi" });
            Check(answer.IsSuccessStatusCode, $"işlem: {answer.StatusCode}");
            Check((await phone.AskAsync()).Status == HttpStatusCode.Unauthorized, "eldeki belirteç geçti");
            Check((await other.RefreshAsync()).Status == HttpStatusCode.Unauthorized, "yenileme geçti");
            var alive = true;
            for (var i = 0; i < 20 && alive; i++)
            {
                try { alive = await hub.InvokeAsync("Typing", "yok", false).WaitAsync(TimeSpan.FromSeconds(3)) is null; await Task.Delay(100); }
                catch (Exception e) { alive = e is TimeoutException; }
            }
            Check(!alive, "açık bağlantı düşmedi");
        }
    }

    public async Task Ayni_belirtec_iki_kez_yenilenemez()
    {
        for (var round = 0; round < 8; round++)
        {
            var user = await _accounts.UserAsync(false);
            using var phone = await SignedInAsync(user);
            var first = phone.Refresh;
            var answers = await Task.WhenAll(Enumerable.Range(0, 4).Select(_ => Task.Run(() => phone.RefreshAsync(first))));
            Check(answers.Count(a => a.Status == HttpStatusCode.OK) == 1, "bir belirteçten birden çok oturum çıktı");
            Check((await phone.RefreshAsync(first)).Error is not "", "kullanılmış belirteç geçti");
            Check((await phone.AskAsync()).Status == HttpStatusCode.Unauthorized, "yinelenen belirteç oturumu kapatmadı");
        }
    }

    public async Task Gruptan_cikan_bekleyen_mesajini_degistiremez()
    {
        using var room = await server.RoomAsync(2, 0);
        var (id, author) = (Guid.NewGuid(), room[1]);
        var text = server.Service<Mimir.Api.Services.Security.IMessageCrypto>().Encrypt("ilk");
        await server.WithDbAsync(async db =>
        {
            db.Messages.Add(new Message { Id = id, ConversationId = room.Id, SenderId = author.Id, CreatedAt = DateTime.UtcNow, Iv = text.Iv, Ciphertext = text.Ciphertext, Tag = text.Tag });
            await db.SaveChangesAsync();
            return await db.ConversationMembers.Where(m => m.ConversationId == room.Id && m.UserId == author.Id)
                .ExecuteUpdateAsync(s => s.SetProperty(m => m.LeftAt, DateTime.UtcNow));
        });
        var user = await server.WithDbAsync(db => db.Users.SingleAsync(u => u.Id == author.Id));
        using var http = _accounts.From("127.0.3.250");
        http.DefaultRequestHeaders.Authorization = new("Bearer", server.Service<IJwtService>().IssueAccessToken(user).Value);
        var answer = await http.PatchAsJsonAsync($"api/messages/{id}", new { content = "sonra" });
        Check(answer.StatusCode == HttpStatusCode.Forbidden, $"düzenleme: {answer.StatusCode}");
    }
}
