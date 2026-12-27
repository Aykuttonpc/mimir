using System.Security.Cryptography;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Services.Email;

namespace Mimir.Api.Services.Security;

/// <summary>
/// E-postaya giden tek kullanımlık kodla şifre yenileme. Kod posta kutusunun sahibini de kanıtladığından
/// doğrulama bağlantısı ulaşmamış ya da süresi dolmuş kayıtları da ilerletir.
/// </summary>
public class PasswordReset(
    IServiceScopeFactory scopes, IPasswordHasher hasher, TokenGenerator tokens, IEmailSender email, ILogger<PasswordReset> logger)
{
    public const int MaxAttempts = 5;
    public const int MaxCodesPerHour = 5;
    public static readonly TimeSpan Lifetime = TimeSpan.FromMinutes(15);

    /// <summary> İstekten bağımsız çalışır; hata yalnızca günlüğe düşer. </summary>
    public async Task SendCodeAsync(string usernameOrEmail)
    {
        await Task.Yield();
        try
        {
            using var scope = scopes.CreateScope();
            var db = scope.ServiceProvider.GetRequiredService<MimirDbContext>();
            var user = await FindAsync(db, usernameOrEmail, CancellationToken.None);
            if (user is null) return;

            var now = DateTime.UtcNow;
            var hourAgo = now.AddHours(-1);
            var sent = await Codes(db, user.Id).CountAsync(o => o.CreatedAt > hourAgo);
            if (sent >= MaxCodesPerHour) return;

            var code = RandomNumberGenerator.GetInt32(100_000_000).ToString("D8");
            // Son gönderilen kod geçerlidir.
            await Codes(db, user.Id).Where(o => o.UsedAt == null).ExecuteUpdateAsync(s => s.SetProperty(o => o.UsedAt, now));
            db.OtpCodes.Add(new OtpCode
            {
                UserId = user.Id,
                Purpose = OtpPurpose.ResetPassword,
                CodeHash = Hash(user.Id, code),
                CreatedAt = now,
                ExpiresAt = now + Lifetime,
            });
            await db.SaveChangesAsync();

            await email.SendAsync(user.Email, "Mimir — Şifre yenileme kodu",
                $"Merhaba {user.Username},\n\nŞifre yenileme kodun: {code}\n\nKodu Mimir uygulamasındaki \"Şifremi unuttum\" ekranına yaz. " +
                $"{Lifetime.TotalMinutes:0} dakika geçerli.\n\nBunu sen istemediysen bir şey yapman gerekmez; kodu kimseyle paylaşma.",
                CancellationToken.None);
        }
        catch (Exception e)
        {
            logger.LogError(e, "Şifre yenileme kodu gönderilemedi");
        }
    }

    /// <returns> Hesabın yeni durumu; kod geçmezse null. </returns>
    public async Task<UserStatus?> ApplyAsync(string usernameOrEmail, string code, string newPassword, CancellationToken ct)
    {
        using var scope = scopes.CreateScope();
        var db = scope.ServiceProvider.GetRequiredService<MimirDbContext>();
        var user = await FindAsync(db, usernameOrEmail, ct);
        if (user is null) return null;

        var now = DateTime.UtcNow;
        var otp = await Codes(db, user.Id).AsNoTracking()
            .Where(o => o.UsedAt == null && o.ExpiresAt > now)
            .OrderByDescending(o => o.CreatedAt).FirstOrDefaultAsync(ct);
        if (otp is null) return null;

        // Hak, karşılaştırmadan önce düşülür; aynı anda gelen denemeler sınırı aşamaz.
        var counted = await db.OtpCodes
            .Where(o => o.Id == otp.Id && o.UsedAt == null && o.AttemptCount < MaxAttempts)
            .ExecuteUpdateAsync(s => s.SetProperty(o => o.AttemptCount, o => o.AttemptCount + 1), ct);
        if (counted == 0) return null;

        var digits = string.Concat(code.Where(char.IsAsciiDigit));
        if (!CryptographicOperations.FixedTimeEquals(
                Convert.FromHexString(otp.CodeHash), Convert.FromHexString(Hash(user.Id, digits)))) return null;

        var passwordHash = hasher.Hash(newPassword);
        await using var change = await db.Database.BeginTransactionAsync(ct);
        var spent = await db.OtpCodes.Where(o => o.Id == otp.Id && o.UsedAt == null)
            .ExecuteUpdateAsync(s => s.SetProperty(o => o.UsedAt, now), ct);
        if (spent == 0) return null;

        user.PasswordHash = passwordHash;
        user.UpdatedAt = now;
        if (user.Status == UserStatus.PendingEmail) user.Status = UserStatus.PendingAdmin;
        await db.SaveChangesAsync(ct);
        var sessions = scope.ServiceProvider.GetRequiredService<DeviceSessions>();
        var closed = await sessions.CloseAllAsync(user.Id, "password_reset", ct);
        await change.CommitAsync(ct);
        sessions.Drop(user.Id, closed);
        logger.LogInformation("Password reset for user {UserId}", user.Id);
        return user.Status;
    }

    private static IQueryable<OtpCode> Codes(MimirDbContext db, Guid user) =>
        db.OtpCodes.Where(o => o.UserId == user && o.Purpose == OtpPurpose.ResetPassword);

    private static Task<User?> FindAsync(MimirDbContext db, string usernameOrEmail, CancellationToken ct)
    {
        var input = usernameOrEmail.Trim();
        var lower = input.ToLowerInvariant();
        return db.Users.FirstOrDefaultAsync(
            u => (u.Username == input || u.Email == lower) && u.Status != UserStatus.Suspended && u.Status != UserStatus.Deleted, ct);
    }

    // Kısa kod kullanıcıya bağlanır; iki kişinin aynı kodu birbirinin yerine geçmez.
    private string Hash(Guid user, string code) => tokens.Sha256Hex($"{user:N}:{code}");
}
