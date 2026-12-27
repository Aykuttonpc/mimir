using System.Net.Http.Json;
using System.Text.Json;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Services.Security;

namespace Mimir.Api.LevelTests;

/// <summary> Şifre yenileme. Uçlar IP başına sınırlı olduğundan çoğu sınama hizmeti doğrudan çağırır. </summary>
public sealed class AccountTests(TestServer server)
{
    private const string New = "yepyeni-parola";

    private static void Check(bool ok, string message) { if (!ok) throw new CheckFailed(message); }

    private Task<T> Db<T>(Func<MimirDbContext, Task<T>> work) => server.InScopeAsync(s => work(s.GetRequiredService<MimirDbContext>()));
    private Task<T> Reset<T>(Func<PasswordReset, Task<T>> work) => server.InScopeAsync(s => work(s.GetRequiredService<PasswordReset>()));

    private async Task<string> CodeAsync(string account, string username)
    {
        await Reset(async r => { await r.SendCodeAsync(account); return 0; });
        return server.LastCode(username) ?? throw new CheckFailed("kod e-postası çıkmadı");
    }

    private Task<UserStatus?> Apply(string account, string code) => Reset(r => r.ApplyAsync(account, code, New, default));

    public async Task SifreUctanUcaYenilenirVeOturumlarKapanir()
    {
        var user = await server.UserAsync();
        await Db(async db =>
        {
            db.RefreshTokens.Add(new RefreshToken { UserId = user.Id, TokenHash = Guid.NewGuid().ToString("N"), ExpiresAt = DateTime.UtcNow.AddDays(1) });
            return await db.SaveChangesAsync();
        });
        using var asked = await server.PostAsync("api/auth/forgot-password", new { usernameOrEmail = user.Email });
        Check((int)asked.StatusCode == 202, $"istek {(int)asked.StatusCode}");
        string? code = null;
        for (var i = 0; i < 50 && code is null; i++) { await Task.Delay(100); code = server.LastCode(user.Username); }
        Check(code is not null, "kod e-postası çıkmadı");
        using var done = await server.PostAsync("api/auth/reset-password", new { usernameOrEmail = user.Username, code, newPassword = New });
        var body = await done.Content.ReadFromJsonAsync<JsonElement>();
        Check(done.IsSuccessStatusCode && body.GetProperty("status").GetString() == "Active", $"yenileme {(int)done.StatusCode} {body}");
        Check(await Db(db => db.RefreshTokens.AllAsync(r => r.UserId != user.Id || r.RevokedAt != null)), "eski oturum açık kaldı");
        using var login = await server.PostAsync("api/auth/login", new { usernameOrEmail = user.Username, password = New });
        Check(login.IsSuccessStatusCode, $"yeni şifreyle giriş {(int)login.StatusCode}");
    }

    public async Task OlmayanHesapAyniYanitiAlir()
    {
        using var asked = await server.PostAsync("api/auth/forgot-password", new { usernameOrEmail = "yok@localhost" });
        Check((int)asked.StatusCode == 202 && (await asked.Content.ReadAsStringAsync()).Length == 0, "yanıt farklı");
        Check(await Apply("yok@localhost", "12345678") is null, "olmayan hesap yenilendi");
    }

    public async Task KodBirKezGecer()
    {
        var user = await server.UserAsync();
        var code = await CodeAsync(user.Username, user.Username);
        var results = await Task.WhenAll(Enumerable.Range(0, 4).Select(_ => Apply(user.Username, code)));
        Check(results.Count(r => r is not null) == 1, $"{results.Count(r => r is not null)} kez geçti");
        Check(await Apply(user.Username, code) is null, "kullanılmış kod geçti");
    }

    public async Task BesYanlistanSonraDogruKodDaGecmez()
    {
        var user = await server.UserAsync();
        var code = await CodeAsync(user.Username, user.Username);
        var wrong = code == "00000000" ? "11111111" : "00000000";
        await Task.WhenAll(Enumerable.Range(0, 12).Select(_ => Apply(user.Username, wrong)));
        Check(await Db(db => db.OtpCodes.Where(o => o.UserId == user.Id).Select(o => o.AttemptCount).SingleAsync()) == PasswordReset.MaxAttempts, "deneme sayısı aştı");
        Check(await Apply(user.Username, code) is null, "kilitli kod geçti");
    }

    public async Task YeniKodEskisiniGecersizKilar()
    {
        var user = await server.UserAsync();
        var first = await CodeAsync(user.Username, user.Username);
        var second = await CodeAsync(user.Username, user.Username);
        Check(first == second || await Apply(user.Username, first) is null, "eski kod geçti");
        Check(await Apply(user.Username, $" {second[..4]} {second[4..]} ") is not null, "yeni kod geçmedi");
    }

    public async Task BaskasininKoduGecmez()
    {
        var a = await server.UserAsync();
        var b = await server.UserAsync();
        var code = await CodeAsync(a.Username, a.Username);
        var other = await CodeAsync(b.Username, b.Username);
        Check(code == other || await Apply(b.Username, code) is null, "başka hesabın kodu geçti");
    }

    public async Task SuresiDolanKodGecmez()
    {
        var user = await server.UserAsync();
        var code = await CodeAsync(user.Username, user.Username);
        await Db(db => db.OtpCodes.Where(o => o.UserId == user.Id).ExecuteUpdateAsync(s => s.SetProperty(o => o.ExpiresAt, DateTime.UtcNow.AddSeconds(-1))));
        Check(await Apply(user.Username, code) is null, "süresi dolan kod geçti");
    }

    public async Task SaatteBestenFazlaKodGitmez()
    {
        var user = await server.UserAsync();
        for (var i = 0; i < PasswordReset.MaxCodesPerHour + 2; i++) await CodeAsync(user.Username, user.Username);
        Check(await Db(db => db.OtpCodes.CountAsync(o => o.UserId == user.Id)) == PasswordReset.MaxCodesPerHour, "sınır aşıldı");
    }

    public async Task DogrulanmamisKayitYoneticiOnayinaGecer()
    {
        var user = await server.UserAsync();
        await Status(user, UserStatus.PendingEmail);
        var code = await CodeAsync(user.Email, user.Username);
        Check(await Apply(user.Email, code) == UserStatus.PendingAdmin, "kayıt ilerlemedi");
        await Status(user, UserStatus.Suspended);
        Check(await Apply(user.Email, code) is null, "askıdaki hesap yenilendi");
    }

    public async Task SifreKoduDogrulamaBaglantisiSayilmaz()
    {
        var user = await server.UserAsync();
        await Status(user, UserStatus.PendingEmail);
        await Db(async db =>
        {
            var hash = await server.InScopeAsync(s => Task.FromResult(s.GetRequiredService<TokenGenerator>().Sha256Hex("deneme-" + user.Id)));
            db.OtpCodes.Add(new OtpCode { UserId = user.Id, Purpose = OtpPurpose.ResetPassword, CodeHash = hash, ExpiresAt = DateTime.UtcNow.AddMinutes(5) });
            return await db.SaveChangesAsync();
        });
        using var reply = await server.GetAsync($"api/auth/verify-email?token=deneme-{user.Id}");
        Check((int)reply.StatusCode == 400, $"doğrulama {(int)reply.StatusCode}");
    }

    private Task<int> Status(User user, UserStatus status) =>
        Db(db => db.Users.Where(u => u.Id == user.Id).ExecuteUpdateAsync(s => s.SetProperty(u => u.Status, status)));

    private const string Password = "silinecek-parola";

    private async Task<User> WithPasswordAsync(bool admin = false)
    {
        var user = await server.UserAsync();
        await server.InScopeAsync(async s =>
        {
            var hash = s.GetRequiredService<IPasswordHasher>().Hash(Password);
            return await s.GetRequiredService<MimirDbContext>().Users.Where(u => u.Id == user.Id).ExecuteUpdateAsync(
                x => x.SetProperty(u => u.PasswordHash, hash).SetProperty(u => u.IsAdmin, admin));
        });
        return user;
    }

    private Task<string?> Delete(User user, string password = Password) =>
        server.InScopeAsync(s => s.GetRequiredService<AccountDeletion>().DeleteAsync(user.Id, password, default));

    public async Task HesapSilmeSifreIster()
    {
        var user = await WithPasswordAsync();
        var (status, body) = await server.CallAsync(user, HttpMethod.Post, "api/me/delete", new { password = "yanlis-parola" });
        Check(status == 400 && body.GetProperty("error").GetString() == "current_password_incorrect", $"yanıt {status} {body}");
        Check(await Db(db => db.Users.AnyAsync(u => u.Id == user.Id && u.Status == UserStatus.Active)), "yanlış şifreyle silindi");
        (status, _) = await server.CallAsync(user, HttpMethod.Post, "api/me/delete", new { password = Password });
        Check(status == 204, $"silme {status}");
        using var login = await server.PostAsync("api/auth/login", new { usernameOrEmail = user.Username, password = Password });
        Check((int)login.StatusCode == 401, $"silinen hesapla giriş {(int)login.StatusCode}");
        Check(await Delete(user) == "current_password_incorrect", "ikinci silme geçti");
    }

    /// <summary> Kullanıcıya bağlı her tablo taranır; sonradan eklenen bir tablo da burada yakalanır. </summary>
    public async Task SilinenHesaptanAnonimSatirDisindaBirSeyKalmaz()
    {
        var user = await WithPasswordAsync();
        var other = await server.UserAsync();
        var shared = await server.RoomAsync(60, user, other);
        var alone = await server.RoomAsync(60, user);
        await Db(async db =>
        {
            var dm = new Conversation { Type = ConversationType.Dm, CreatedById = user.Id };
            var device = new CryptoDevice { UserId = user.Id, Curve25519Key = Guid.NewGuid().ToString("N"), Ed25519Key = Guid.NewGuid().ToString("N") };
            var session = new UserSession { UserId = user.Id };
            db.AddRange(dm, device, session,
                new ConversationMember { ConversationId = dm.Id, UserId = user.Id },
                new ConversationMember { ConversationId = dm.Id, UserId = other.Id },
                new RefreshToken { UserId = user.Id, TokenHash = Guid.NewGuid().ToString("N"), ExpiresAt = DateTime.UtcNow.AddDays(1) },
                new Friendship { RequesterId = other.Id, AddresseeId = user.Id, Status = FriendshipStatus.Accepted },
                new Message { ConversationId = dm.Id, SenderId = user.Id, Iv = new byte[12], Ciphertext = [1], Tag = new byte[16] },
                new RemovedDevice { UserId = user.Id, Curve25519Key = Guid.NewGuid().ToString("N"), Ed25519Key = Guid.NewGuid().ToString("N") },
                new OtpCode { UserId = user.Id, Purpose = OtpPurpose.ResetPassword, CodeHash = "x", ExpiresAt = DateTime.UtcNow.AddDays(1) },
                new PomodoroLesson { UserId = user.Id, Name = "Matematik" },
                new PomodoroCard { ConversationId = shared, Title = "Ortak iş", CreatedById = user.Id, AssigneeId = user.Id });
            return await db.SaveChangesAsync();
        });

        Check(await Delete(user) is null, "silinemedi");

        var left = await Db(async db =>
        {
            // Üyelik ve grup anahtarı kayıtları kalan üyeler için durur.
            string[] kept = ["conversation_members", "conversations", "mls_members", "mls_commits", "mls_welcomes"];
            var found = new List<string>();
            foreach (var type in db.Model.GetEntityTypes())
            {
                var table = type.GetTableName()!;
                if (table == "users" || kept.Contains(table)) continue;
                foreach (var property in type.GetProperties().Where(p => p.ClrType == typeof(Guid) || p.ClrType == typeof(Guid?)))
                {
                    var count = await db.Database.SqlQueryRaw<int>(
                        $"SELECT count(*)::int AS \"Value\" FROM {table} WHERE \"{property.GetColumnName()}\" = {{0}}", user.Id).SingleAsync();
                    if (count > 0) found.Add($"{table}.{property.GetColumnName()}");
                }
            }
            return found;
        });
        Check(left.Count == 0, "kalan kayıt: " + string.Join(", ", left));

        var row = await Db(db => db.Users.AsNoTracking().SingleAsync(u => u.Id == user.Id));
        Check(row.Status == UserStatus.Deleted && row.Username.StartsWith("Silinmiş hesap ") && !row.Email.Contains(user.Email) && row.FriendKey is null,
            $"satır anonim değil: {row.Username} {row.Email}");
        Check(!await Db(db => db.Conversations.AnyAsync(c => c.Id == alone)), "tek kişilik grup kaldı");
        Check(await Db(db => db.ConversationMembers.AnyAsync(m => m.ConversationId == shared && m.UserId == other.Id && m.Role == ConversationMemberRole.Owner)),
            "sahiplik geçmedi");
        Check(await Db(db => db.PomodoroCards.AnyAsync(c => c.ConversationId == shared && c.CreatedById == null)), "ortak kart silindi");
        var (status, _) = await server.CallAsync(other, HttpMethod.Get, "api/conversations");
        Check(status == 200, $"karşı tarafın sohbet listesi {status}");
    }

    public async Task SonYoneticiSilinemez()
    {
        await Db(db => db.Users.ExecuteUpdateAsync(s => s.SetProperty(u => u.IsAdmin, false)));
        var first = await WithPasswordAsync(admin: true);
        Check(await Delete(first) == "last_admin", "son yönetici silindi");
        var second = await WithPasswordAsync(admin: true);
        var results = await Task.WhenAll(Delete(first), Delete(second));
        Check(results.Count(r => r is null) == 1 && results.Contains("last_admin"), "iki yönetici birden: " + string.Join(", ", results));
    }

    public async Task SilinenHesabinSifresiYenilenemez()
    {
        var user = await WithPasswordAsync();
        Check(await Delete(user) is null, "silinemedi");
        var name = await Db(db => db.Users.Where(u => u.Id == user.Id).Select(u => u.Username).SingleAsync());
        await Reset(async r => { await r.SendCodeAsync(name); return 0; });
        Check(server.LastCode(name) is null, "silinen hesaba kod gitti");
    }
}
