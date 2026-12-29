using System.Text;
using System.Threading.RateLimiting;
using Microsoft.AspNetCore.Authentication.JwtBearer;
using Microsoft.AspNetCore.HttpOverrides;
using Microsoft.AspNetCore.RateLimiting;
using Microsoft.EntityFrameworkCore;
using Microsoft.IdentityModel.Tokens;
using Mimir.Api.Data;
using Mimir.Api.Hubs;
using Mimir.Api.Middleware;
using Mimir.Api.Services.Email;
using Mimir.Api.Services.Presence;
using Mimir.Api.Services.Push;
using Mimir.Api.Services.Security;
using Serilog;
using StackExchange.Redis;

var builder = WebApplication.CreateBuilder(args);

// ─────────────────────────── Logging ───────────────────────────
builder.Host.UseSerilog((ctx, lc) => lc
    .ReadFrom.Configuration(ctx.Configuration)
    .Enrich.FromLogContext()
    .WriteTo.Console(outputTemplate:
        "[{Timestamp:HH:mm:ss} {Level:u3}] {Message:lj} {Properties:j}{NewLine}{Exception}"));

// ─────────────────────────── Database ──────────────────────────
var connStr = builder.Configuration.GetConnectionString("Default")
    ?? throw new InvalidOperationException("ConnectionStrings:Default missing");
builder.Services.AddDbContext<MimirDbContext>(opts => opts.UseNpgsql(connStr));

// ─────────────────────────── Redis ─────────────────────────────
var redisConnStr = builder.Configuration["Redis:ConnectionString"]
    ?? throw new InvalidOperationException("Redis:ConnectionString missing");
// Redis geç açılırsa ilk istekler hata alıp canlı bağlantıları düşürmesin; bağlantı arkadan denenir.
var redisOptions = ConfigurationOptions.Parse(redisConnStr);
redisOptions.AbortOnConnectFail = false;
builder.Services.AddSingleton<IConnectionMultiplexer>(_ => ConnectionMultiplexer.Connect(redisOptions));

// ─────────────────────────── Auth (JWT) ────────────────────────
var jwt = builder.Configuration.GetSection("Jwt");
var jwtKey = jwt["Key"] ?? throw new InvalidOperationException("Jwt:Key missing");
if (jwtKey.Length < 32)
    throw new InvalidOperationException("Jwt:Key must be at least 32 chars");

builder.Services.AddAuthentication(JwtBearerDefaults.AuthenticationScheme)
    .AddJwtBearer(opts =>
    {
        opts.TokenValidationParameters = new TokenValidationParameters
        {
            ValidateIssuer = true,
            ValidateAudience = true,
            ValidateLifetime = true,
            ValidateIssuerSigningKey = true,
            ValidIssuer = jwt["Issuer"],
            ValidAudience = jwt["Audience"],
            IssuerSigningKey = new SymmetricSecurityKey(Encoding.UTF8.GetBytes(jwtKey)),
            ClockSkew = TimeSpan.FromSeconds(30),
        };

        // SignalR JWT — query string'den access_token okuma (WebSocket header'a token koyamıyor)
        opts.Events = new JwtBearerEvents
        {
            OnMessageReceived = ctx =>
            {
                var accessToken = ctx.Request.Query["access_token"];
                var path = ctx.HttpContext.Request.Path;
                if (!string.IsNullOrEmpty(accessToken) && path.StartsWithSegments("/hubs"))
                    ctx.Token = accessToken;
                return Task.CompletedTask;
            },
            // Kaldırılan cihazın elindeki belirteç, süresi dolmadan da geçersizdir.
            OnTokenValidated = async ctx =>
            {
                if (SessionGate.SessionOf(ctx.Principal) is not { } session) return;
                var services = ctx.HttpContext.RequestServices;
                var reason = await services.GetRequiredService<SessionGate>().ClosedReasonAsync(
                    services.GetRequiredService<MimirDbContext>(), session, ctx.HttpContext.RequestAborted);
                if (reason is null) return;
                ctx.HttpContext.Items[SessionGate.Claim] = reason;
                ctx.Fail(reason);
            },
            OnChallenge = ctx =>
            {
                if (ctx.HttpContext.Items[SessionGate.Claim] is not string reason) return Task.CompletedTask;
                ctx.HandleResponse();
                ctx.Response.StatusCode = StatusCodes.Status401Unauthorized;
                return ctx.Response.WriteAsJsonAsync(new { error = reason });
            },
        };
    });
builder.Services.AddAuthorization(opts =>
{
    opts.AddPolicy("Admin", p => p.RequireClaim("admin", "true").AddRequirements(new AdminNetworkRequirement()));
});
builder.Services.AddHttpContextAccessor();
builder.Services.AddSingleton<AdminNetwork>();
builder.Services.AddSingleton<Microsoft.AspNetCore.Authorization.IAuthorizationHandler>(s => s.GetRequiredService<AdminNetwork>());

// ─────────────────────────── App Services ──────────────────────
builder.Services.AddSingleton<TokenGenerator>();
builder.Services.AddSingleton<IPasswordHasher, BCryptPasswordHasher>();
builder.Services.AddSingleton<IJwtService, JwtService>();
builder.Services.AddSingleton<PasswordReset>();
builder.Services.AddSingleton<SessionGate>();
builder.Services.AddScoped<DeviceSessions>();
builder.Services.AddScoped<AccountDeletion>();

// Email: Smtp:Host varsa gerçek SMTP, yoksa console fallback (mock)
var smtpHost = builder.Configuration["Smtp:Host"];
if (!string.IsNullOrWhiteSpace(smtpHost))
    builder.Services.AddSingleton<IEmailSender, SmtpEmailSender>();
else
    builder.Services.AddSingleton<IEmailSender, ConsoleEmailSender>();

// Message crypto (DM at-rest, ADR-012)
builder.Services.AddSingleton<IMessageCrypto, AesGcmMessageCrypto>();

// Friendship gating (ADR-016)
builder.Services.AddScoped<IFriendshipChecker, FriendshipChecker>();

// Sprint #14 — Conversation domain helper (membership lookup, idempotent DM, activity touch)
builder.Services.AddScoped<Mimir.Api.Services.Conversations.IConversationService,
    Mimir.Api.Services.Conversations.ConversationService>();
builder.Services.AddScoped<Mimir.Api.Services.Conversations.GroupKeyService>();
builder.Services.AddScoped<Mimir.Api.Services.Conversations.GroupMembership>();

// FCM push (ADR-017) — signal-only. Singleton, eager-resolved aşağıda.
builder.Services.AddSingleton<FcmDispatcher>();
builder.Services.AddSingleton<ApnsDispatcher>();
builder.Services.AddSingleton<IPushDispatcher, PushFanout>();

// Presence tracker (Sprint #11) — in-memory, single-instance MVP. Multi-replica → Redis.
builder.Services.AddSingleton<PresenceTracker>();
builder.Services.AddSingleton<Mimir.Api.Services.Calls.PendingCallStore>();
builder.Services.AddSingleton<Mimir.Api.Services.Calls.GroupCallService>();
builder.Services.AddHostedService<Mimir.Api.Services.Calls.CallHandover>();
builder.Services.AddSingleton<Mimir.Api.Services.Pomodoro.RoomPulse>();
builder.Services.AddScoped<Mimir.Api.Services.Pomodoro.LessonService>();
builder.Services.AddScoped<Mimir.Api.Services.Pomodoro.BoardService>();
builder.Services.AddScoped<Mimir.Api.Services.Pomodoro.CalendarService>();
builder.Services.AddScoped<Mimir.Api.Services.Pomodoro.LogbookService>();
builder.Services.AddScoped<Mimir.Api.Services.Pomodoro.LevelService>();
builder.Services.AddScoped<Mimir.Api.Services.Pomodoro.PomodoroService>();
builder.Services.AddHostedService<Mimir.Api.Services.Pomodoro.RoomClock>();
builder.Services.AddSingleton<Mimir.Api.Services.Pomodoro.RoomMail>();
builder.Services.AddHostedService<Mimir.Api.Services.Pomodoro.DueReminder>();
builder.Services.AddHostedService<Mimir.Api.Services.Conversations.MessagePurgeService>();
builder.Services.AddSingleton<Mimir.Api.Services.Photos.PhotoStore>();
builder.Services.AddHostedService<Mimir.Api.Services.Photos.PhotoPurgeService>();

// ─────────────────────────── Rate Limit (T-014) ─────────────────
// IP-based fixed window. Single-instance MVP'de yeterli; multi-replica olduğunda Redis-distributed'a taşınır.
builder.Services.AddRateLimiter(opts =>
{
    opts.RejectionStatusCode = StatusCodes.Status429TooManyRequests;

    static RateLimitPartition<string> ByIp(HttpContext ctx, int permits, TimeSpan window)
    {
        var key = ctx.Connection.RemoteIpAddress?.ToString() ?? "unknown";
        return RateLimitPartition.GetFixedWindowLimiter(key, _ => new FixedWindowRateLimiterOptions
        {
            PermitLimit = permits,
            Window = window,
            QueueLimit = 0,
        });
    }

    // Oturumlu uç noktalar: aynı ağdaki kullanıcılar birbirinin kotasını yemesin.
    static RateLimitPartition<string> ByUser(HttpContext ctx, int permits, TimeSpan window)
    {
        var key = ctx.User.FindFirst(System.Security.Claims.ClaimTypes.NameIdentifier)?.Value
                  ?? ctx.User.FindFirst("sub")?.Value
                  ?? ctx.Connection.RemoteIpAddress?.ToString() ?? "unknown";
        return RateLimitPartition.GetFixedWindowLimiter(key, _ => new FixedWindowRateLimiterOptions
        {
            PermitLimit = permits,
            Window = window,
            QueueLimit = 0,
        });
    }

    opts.AddPolicy("auth-register",        ctx => ByIp(ctx, 5,  TimeSpan.FromMinutes(1)));
    opts.AddPolicy("auth-login",           ctx => ByIp(ctx, 10, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("auth-verify",          ctx => ByIp(ctx, 30, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("auth-change-password", ctx => ByIp(ctx, 5,  TimeSpan.FromMinutes(1)));
    opts.AddPolicy("auth-forgot",          ctx => ByIp(ctx, 5,  TimeSpan.FromMinutes(1)));
    opts.AddPolicy("auth-reset",           ctx => ByIp(ctx, 10, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("admin-invite",         ctx => ByIp(ctx, 20, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("friend-request",       ctx => ByIp(ctx, 5,  TimeSpan.FromMinutes(1)));
    opts.AddPolicy("friend-code-create",   ctx => ByUser(ctx, 20, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("friend-code-redeem",   ctx => ByUser(ctx, 10, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("avatar",               ctx => ByUser(ctx, 10, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("room-cheer",           ctx => ByUser(ctx, 60, TimeSpan.FromMinutes(1)));
    // Yedi kişiye durum ve istenen görüntü boyutu ayrı ayrı şifrelenip gönderilir.
    opts.AddPolicy("message-send",         ctx => ByUser(ctx, 240, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("conversation-create",  ctx => ByUser(ctx, 20, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("room-write",           ctx => ByUser(ctx, 300, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("call-signal",          ctx => ByUser(ctx, 300, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("call-beat",            ctx => ByUser(ctx, 90, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("photo-upload",         ctx => ByUser(ctx, 20, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("photo-download",       ctx => ByUser(ctx, 240, TimeSpan.FromMinutes(1)));
    opts.AddPolicy("keys-write",           ctx => ByUser(ctx, 20, TimeSpan.FromMinutes(1)));
    // Sıkı tutulur: bir arkadaş karşı tarafın tek kullanımlık anahtarlarını tüketemesin.
    opts.AddPolicy("keys-claim",           ctx => ByUser(ctx, 20, TimeSpan.FromMinutes(1)));
    // Her commit bütün cihazlara iş çıkarır.
    opts.AddPolicy("mls-write",            ctx => ByUser(ctx, 60, TimeSpan.FromMinutes(1)));
});

// ─────────────────────────── SignalR ───────────────────────────
// Şifreli arama teklifi her alıcı cihaz için ayrı zarf taşır; varsayılan 32 KB dar kalır.
builder.Services.AddSignalR(o => o.MaximumReceiveMessageSize = 128 * 1024);

// ─────────────────────────── Web ───────────────────────────────
builder.Services.AddControllers();
builder.Services.AddOpenApi();

// Forwarded headers — nginx /mimir/ prefix yüzünden client IP doğru aktarılsın
builder.Services.Configure<ForwardedHeadersOptions>(opts =>
{
    opts.ForwardedHeaders = ForwardedHeaders.XForwardedFor | ForwardedHeaders.XForwardedProto;
    opts.KnownNetworks.Clear();
    opts.KnownProxies.Clear();
    // Docker default subnet'lerini trust et — nginx container bunlardan birinde
    // Aksi halde X-Forwarded-For ignore edilir, rate limit nginx-IP-bazlı bucket olur (yanlış)
    opts.KnownNetworks.Add(new Microsoft.AspNetCore.HttpOverrides.IPNetwork(System.Net.IPAddress.Parse("172.16.0.0"), 12));
    opts.KnownNetworks.Add(new Microsoft.AspNetCore.HttpOverrides.IPNetwork(System.Net.IPAddress.Parse("10.0.0.0"), 8));
});

// ─────────────────────────── Health ────────────────────────────
builder.Services.AddHealthChecks()
    .AddNpgSql(connStr, name: "postgres", tags: new[] { "ready" })
    .AddRedis(redisConnStr, name: "redis", tags: new[] { "ready" });

// ─────────────────────────── Pipeline ──────────────────────────
var app = builder.Build();

// ─────────────────────────── DB Migrate + Bootstrap Admin Seed ──
// Startup migration — single-instance deploy. Multi-replica'ya geçilirse
// init-container veya migration job pattern'ine taşı (concurrent migrate race).
using (var scope = app.Services.CreateScope())
{
    var sp = scope.ServiceProvider;
    var db = sp.GetRequiredService<MimirDbContext>();
    db.Database.Migrate();

    // Admin:Bootstrap{Email,Password,Username} env'inde set ise + henüz hiç admin yoksa, oluştur.
    var config = sp.GetRequiredService<IConfiguration>();
    var bootEmail = config["Admin:BootstrapEmail"];
    var bootPassword = config["Admin:BootstrapPassword"];
    var bootUsername = config["Admin:BootstrapUsername"] ?? "admin";
    var bootLogger = sp.GetRequiredService<ILoggerFactory>().CreateLogger("Bootstrap");

    if (!string.IsNullOrWhiteSpace(bootEmail) && !string.IsNullOrWhiteSpace(bootPassword))
    {
        var hasAdmin = db.Users.Any(u => u.IsAdmin);
        if (!hasAdmin)
        {
            var hasher = sp.GetRequiredService<Mimir.Api.Services.Security.IPasswordHasher>();
            db.Users.Add(new Mimir.Api.Domain.User
            {
                Username = bootUsername,
                Email = bootEmail.Trim().ToLowerInvariant(),
                PasswordHash = hasher.Hash(bootPassword),
                Status = Mimir.Api.Domain.UserStatus.Active,
                IsAdmin = true,
            });
            db.SaveChanges();
            bootLogger.LogInformation("✅ Bootstrap admin user oluşturuldu.");
        }
        else
        {
            bootLogger.LogInformation("Admin user mevcut → bootstrap seed atlandı.");
        }
    }
    else
    {
        bootLogger.LogInformation("Admin:Bootstrap* config yok → bootstrap seed atlandı.");
    }

    // ADR-016 seed: FriendKey eksik kullanıcılara üret + mevcut DM çiftlerini Auto-Accepted friendship
    var tokens = sp.GetRequiredService<Mimir.Api.Services.Security.TokenGenerator>();

    // 1. FriendKey eksik olanlara üret
    var usersWithoutKey = db.Users.Where(u => u.FriendKey == null).ToList();
    foreach (var u in usersWithoutKey)
    {
        for (int i = 0; i < 5; i++)
        {
            var k = tokens.GenerateUrlSafeToken(byteSize: 9);
            if (!db.Users.Any(x => x.FriendKey == k))
            {
                u.FriendKey = k;
                break;
            }
        }
    }
    if (usersWithoutKey.Count > 0)
    {
        db.SaveChanges();
        bootLogger.LogInformation("FriendKey üretildi: {Count} kullanıcı", usersWithoutKey.Count);
    }

    // Sprint #14: Eski DM-pair seed kaldırıldı — AddConversations migration mevcut DM mesajlarını
    // Conversation entity'sine taşıyor (DM = 2 ConversationMember). Friendship auto-accept iş bitti.

    // Eager-init: Redis bağlantısı ilk canlı bağlantıların içinde beklenmesin.
    // FCM — startup'ta yüklensin ki log "FCM ready" veya "disabled" net görünsün.
    sp.GetRequiredService<Mimir.Api.Services.Push.IPushDispatcher>();
    sp.GetRequiredService<IConnectionMultiplexer>();
}

app.UseForwardedHeaders();
app.UseSerilogRequestLogging();

// T-045 / ADR-015: app version gate — eski APK her authenticated path'te 426 alır
app.UseMiddleware<AppVersionGateMiddleware>();

if (app.Environment.IsDevelopment())
{
    app.MapOpenApi();
}

app.UseAuthentication();
app.UseAuthorization();
// WebApplication, MapXxx'ten önce UseRouting'i otomatik ekler. UseRateLimiter Auth/AuthZ sonrası
// + Map* öncesi: route data hazır, rate limit policy attribute'ı okunabiliyor.
app.UseRateLimiter();

app.MapControllers();
app.MapHub<DmHub>("/hubs/dm").RequireAuthorization();

// İzleme panosunun akılda kalan adresi. Asıl adres VPN dışına söylenmez.
app.MapGet("/grafana", (HttpContext http, AdminNetwork network, IConfiguration config) =>
    config["Admin:MonitorUrl"] is { Length: > 0 } url && network.Allows(http.Connection.RemoteIpAddress)
        ? Results.Redirect(url)
        : Results.Text("Bu sayfa yalnızca VPN açıkken çalışır.", statusCode: StatusCodes.Status403Forbidden));

// /health           → fast liveness (sadece process up?)
// /health/ready     → DB + Redis bağlanabilir mi (k8s/orchestration için)
app.MapHealthChecks("/health");
app.MapHealthChecks("/health/ready", new Microsoft.AspNetCore.Diagnostics.HealthChecks.HealthCheckOptions
{
    Predicate = check => check.Tags.Contains("ready")
});

app.Run();
