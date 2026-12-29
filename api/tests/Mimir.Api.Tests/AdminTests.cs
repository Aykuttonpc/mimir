using System.Net;
using System.Net.Http.Json;
using System.Net.Sockets;
using Mimir.Api.Domain;
using Mimir.Api.Services.Security;

namespace Mimir.Api.Tests;

/// <summary> Yönetici hesabı yalnızca izinli ağdan kullanılır (ADR-033). </summary>
public sealed class AdminTests(TestServer server)
{
    public const string Vpn = "127.0.0.2";
    public const string Monitor = "https://izleme.invalid";
    internal const string Password = "sinama-parolasi";

    private static void Check(bool ok, string message) { if (!ok) throw new CheckFailed(message); }

    internal HttpClient From(string address) => new(new SocketsHttpHandler
    {
        AllowAutoRedirect = false,
        ConnectCallback = async (c, ct) =>
        {
            var s = new Socket(AddressFamily.InterNetwork, SocketType.Stream, ProtocolType.Tcp);
            s.Bind(new IPEndPoint(IPAddress.Parse(address), 0));
            await s.ConnectAsync(IPAddress.Loopback, c.DnsEndPoint.Port, ct);
            return new NetworkStream(s, ownsSocket: true);
        },
    }) { BaseAddress = server.Url, DefaultRequestHeaders = { { "X-App-Version", "9.0.0" } } };

    internal async Task<User> UserAsync(bool admin)
    {
        var name = "y" + Guid.NewGuid().ToString("N")[..12];
        var user = new User
        {
            Username = name,
            Email = name + "@localhost",
            PasswordHash = server.Service<IPasswordHasher>().Hash(Password),
            Status = UserStatus.Active,
            IsAdmin = admin,
            FriendKey = Guid.NewGuid().ToString("N")[..12],
        };
        await server.WithDbAsync(db => { db.Users.Add(user); return db.SaveChangesAsync(); });
        return user;
    }

    internal static Task<HttpResponseMessage> Login(HttpClient http, User user, string password = Password) =>
        http.PostAsJsonAsync("api/auth/login", new { usernameOrEmail = user.Username, password });

    public async Task Yonetici_yalnizca_izinli_agdan_girer()
    {
        var (admin, member) = (await UserAsync(true), await UserAsync(false));
        using var outside = From("127.0.0.1");
        using var vpn = From(Vpn);

        var refused = await Login(outside, admin);
        Check(refused.StatusCode == HttpStatusCode.Forbidden, $"dışarıdan yönetici girişi: {refused.StatusCode}");
        Check((await refused.Content.ReadAsStringAsync()).Contains("vpn_required"), "neden bildirilmedi");
        Check((await Login(outside, admin, "yanlis-parola")).StatusCode == HttpStatusCode.Unauthorized, "yanlış parola ayrı yanıt vermeli");
        Check((await Login(outside, member)).IsSuccessStatusCode, "üye dışarıdan giremedi");
        Check((await Login(vpn, admin)).IsSuccessStatusCode, "yönetici izinli ağdan giremedi");

        // Adresini başlıkla değiştirmeye çalışan geçemez.
        using var liar = From("127.0.0.1");
        liar.DefaultRequestHeaders.Add("X-Forwarded-For", Vpn);
        Check((await Login(liar, admin)).StatusCode == HttpStatusCode.Forbidden, "sahte adres başlığı kabul edildi");
    }

    public async Task Disarida_yonetim_kapali_mesajlasma_acik()
    {
        var (admin, member) = (await UserAsync(true), await UserAsync(false));
        var jwt = server.Service<IJwtService>();
        async Task<HttpStatusCode> Get(string from, User who, string path)
        {
            using var http = From(from);
            http.DefaultRequestHeaders.Authorization = new("Bearer", jwt.IssueAccessToken(who).Value);
            return (await http.GetAsync(path)).StatusCode;
        }
        Check(await Get("127.0.0.1", admin, "api/admin/invitations") == HttpStatusCode.Forbidden, "yönetim dışarıdan açık");
        Check(await Get(Vpn, admin, "api/admin/invitations") == HttpStatusCode.OK, "yönetim izinli ağdan kapalı");
        Check(await Get(Vpn, member, "api/admin/invitations") == HttpStatusCode.Forbidden, "üye yönetime girdi");
        Check(await Get("127.0.0.1", admin, "api/admin/monitor") == HttpStatusCode.Forbidden, "izleme adresi dışarıya verildi");
        Check(await Get(Vpn, member, "api/admin/monitor") == HttpStatusCode.Forbidden, "izleme adresi üyeye verildi");
        using var vpn = From(Vpn);
        vpn.DefaultRequestHeaders.Authorization = new("Bearer", jwt.IssueAccessToken(admin).Value);
        Check((await vpn.GetStringAsync("api/admin/monitor")).Contains(Monitor), "yönetici izleme adresini alamadı");
        Check(await Get("127.0.0.1", admin, "api/messages/pending") == HttpStatusCode.OK, "açık oturum mesaj alamadı");
    }

    public async Task Kisa_izleme_adresi_yalnizca_VPNden_yonlendirir()
    {
        async Task<HttpResponseMessage> Open(string from)
        {
            using var http = From(from);
            // Tarayıcı sürüm başlığı göndermez.
            http.DefaultRequestHeaders.Remove("X-App-Version");
            return await http.GetAsync("grafana");
        }
        var refused = await Open("127.0.0.1");
        Check(refused.StatusCode == HttpStatusCode.Forbidden, $"dışarıdan {refused.StatusCode}");
        Check(!(await refused.Content.ReadAsStringAsync()).Contains(Monitor), "izleme adresi dışarıya söylendi");
        var sent = await Open(Vpn);
        Check(sent.StatusCode == HttpStatusCode.Redirect && sent.Headers.Location?.OriginalString == Monitor, $"VPN'den {sent.StatusCode}");
    }
}
