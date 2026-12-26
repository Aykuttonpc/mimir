using System.Net;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.Configuration;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Logging.Abstractions;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Services.Push;

namespace Mimir.Api.LevelTests;

/// <summary> Apple'a giden isteğin biçimi; Apple yerine sahte bir uç dinler. </summary>
public sealed class PushTests(TestServer server)
{
    private const string Live = "aa11", Dead = "bb22", Phone = "cc33";

    private sealed class Apple : HttpMessageHandler
    {
        public readonly List<(HttpRequestMessage Request, string Body)> Seen = [];

        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
        {
            var body = await request.Content!.ReadAsStringAsync(ct);
            lock (Seen) Seen.Add((request, body));
            return request.RequestUri!.AbsolutePath.EndsWith(Dead)
                ? new HttpResponseMessage(HttpStatusCode.BadRequest) { Content = new StringContent("{\"reason\":\"BadDeviceToken\"}") }
                : new HttpResponseMessage(HttpStatusCode.OK);
        }
    }

    private static void Check(bool ok, string message) { if (!ok) throw new CheckFailed(message); }

    public async Task IphoneBildirimiImzaliVeIceriksizGiderOluAdresSilinir()
    {
        var user = await server.UserAsync();
        await server.InScopeAsync(async s =>
        {
            var db = s.GetRequiredService<MimirDbContext>();
            db.UserDeviceTokens.AddRange(
                new UserDeviceToken { UserId = user.Id, FcmToken = Live, Platform = DevicePlatform.Ios },
                new UserDeviceToken { UserId = user.Id, FcmToken = Dead, Platform = DevicePlatform.Ios },
                new UserDeviceToken { UserId = user.Id, FcmToken = Phone, Platform = DevicePlatform.Android });
            return await db.SaveChangesAsync();
        });

        using var key = ECDsa.Create(ECCurve.NamedCurves.nistP256);
        var folder = Directory.CreateTempSubdirectory("mimir-apns");
        var apple = new Apple();
        try
        {
            var file = Path.Combine(folder.FullName, "AuthKey_SINAMA1234.p8");
            await File.WriteAllTextAsync(file, key.ExportPkcs8PrivateKeyPem());
            var config = new ConfigurationBuilder().AddInMemoryCollection(new Dictionary<string, string?>
            {
                ["Apns:KeyPath"] = file, ["Apns:TeamId"] = "TAKIM",
            }).Build();
            await server.InScopeAsync(async s =>
            {
                var push = new ApnsDispatcher(s.GetRequiredService<IServiceScopeFactory>(), config, NullLogger<ApnsDispatcher>.Instance, apple);
                await push.SendAsync(user.Id, "newMessage", "Yeni mesajın var.");
                return 0;
            });
        }
        finally { folder.Delete(true); }

        Check(apple.Seen.Count == 2, $"{apple.Seen.Count} istek gitti");
        var (request, body) = apple.Seen[0];
        Check(request.Version == HttpVersion.Version20, "HTTP/2 değil");
        Check(request.Headers.GetValues("apns-topic").Single() == "com.aykutcincik.mimir", "konu yanlış");
        Check(!body.Contains(user.Id.ToString()) && !body.Contains(user.Username), "kimlik sızdı");
        var jwt = request.Headers.Authorization!.Parameter!.Split('.');
        Check(Json(jwt[0]).GetProperty("kid").GetString() == "SINAMA1234" && Json(jwt[1]).GetProperty("iss").GetString() == "TAKIM", "belirteç yanlış");
        Check(key.VerifyData(Encoding.ASCII.GetBytes($"{jwt[0]}.{jwt[1]}"), Decode(jwt[2]), HashAlgorithmName.SHA256), "imza geçersiz");

        var left = await server.InScopeAsync(s => s.GetRequiredService<MimirDbContext>().UserDeviceTokens
            .Where(t => t.UserId == user.Id).Select(t => t.FcmToken).OrderBy(t => t).ToListAsync());
        Check(left.SequenceEqual([Live, Phone]), $"kalan adresler: {string.Join(",", left)}");
    }

    private static JsonElement Json(string part) => JsonDocument.Parse(Decode(part)).RootElement;

    private static byte[] Decode(string part)
    {
        var text = part.Replace('-', '+').Replace('_', '/');
        return Convert.FromBase64String(text.PadRight((text.Length + 3) / 4 * 4, '='));
    }
}
