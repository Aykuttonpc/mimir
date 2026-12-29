using Microsoft.EntityFrameworkCore;
using Mimir.Api.Domain;

namespace Mimir.Api.Data;

public class MimirDbContext : DbContext
{
    public MimirDbContext(DbContextOptions<MimirDbContext> options) : base(options) { }

    public DbSet<User> Users => Set<User>();
    public DbSet<UserAvatar> UserAvatars => Set<UserAvatar>();
    public DbSet<AvatarKey> AvatarKeys => Set<AvatarKey>();
    public DbSet<Invitation> Invitations => Set<Invitation>();
    public DbSet<OtpCode> OtpCodes => Set<OtpCode>();
    public DbSet<AdminApproval> AdminApprovals => Set<AdminApproval>();
    public DbSet<RefreshToken> RefreshTokens => Set<RefreshToken>();
    public DbSet<UserSession> UserSessions => Set<UserSession>();
    public DbSet<RemovedDevice> RemovedDevices => Set<RemovedDevice>();
    public DbSet<Message> Messages => Set<Message>();
    public DbSet<MessageDelivery> MessageDeliveries => Set<MessageDelivery>();
    public DbSet<Photo> Photos => Set<Photo>();
    public DbSet<Friendship> Friendships => Set<Friendship>();
    public DbSet<FriendCode> FriendCodes => Set<FriendCode>();
    public DbSet<UserDeviceToken> UserDeviceTokens => Set<UserDeviceToken>();
    public DbSet<CryptoDevice> CryptoDevices => Set<CryptoDevice>();
    public DbSet<OneTimeKey> OneTimeKeys => Set<OneTimeKey>();
    public DbSet<Conversation> Conversations => Set<Conversation>();
    public DbSet<ConversationMember> ConversationMembers => Set<ConversationMember>();
    public DbSet<PomodoroRoom> PomodoroRooms => Set<PomodoroRoom>();
    public DbSet<PomodoroSeat> PomodoroSeats => Set<PomodoroSeat>();
    public DbSet<PomodoroFocus> PomodoroFocus => Set<PomodoroFocus>();
    public DbSet<PomodoroCard> PomodoroCards => Set<PomodoroCard>();
    public DbSet<PomodoroVisit> PomodoroVisits => Set<PomodoroVisit>();
    public DbSet<PomodoroSession> PomodoroSessions => Set<PomodoroSession>();
    public DbSet<PomodoroSessionVote> PomodoroSessionVotes => Set<PomodoroSessionVote>();
    public DbSet<MlsGroup> MlsGroups => Set<MlsGroup>();
    public DbSet<MlsKeyPackage> MlsKeyPackages => Set<MlsKeyPackage>();
    public DbSet<MlsMember> MlsMembers => Set<MlsMember>();
    public DbSet<MlsCommit> MlsCommits => Set<MlsCommit>();
    public DbSet<MlsWelcome> MlsWelcomes => Set<MlsWelcome>();
    public DbSet<MlsWelcomeTarget> MlsWelcomeTargets => Set<MlsWelcomeTarget>();
    public DbSet<PomodoroLevel> PomodoroLevels => Set<PomodoroLevel>();
    public DbSet<PomodoroDay> PomodoroDays => Set<PomodoroDay>();
    public DbSet<PomodoroWeek> PomodoroWeeks => Set<PomodoroWeek>();
    public DbSet<PomodoroLesson> PomodoroLessons => Set<PomodoroLesson>();
    public DbSet<PomodoroTask> PomodoroTasks => Set<PomodoroTask>();
    public DbSet<PomodoroLessonDay> PomodoroLessonDays => Set<PomodoroLessonDay>();

    protected override void OnModelCreating(ModelBuilder mb)
    {
        base.OnModelCreating(mb);

        mb.Entity<User>(e =>
        {
            e.ToTable("users");
            e.HasKey(x => x.Id);

            e.Property(x => x.Username).HasMaxLength(50).IsRequired();
            e.Property(x => x.Email).HasMaxLength(254).IsRequired();
            e.Property(x => x.PasswordHash).HasMaxLength(255).IsRequired();
            e.Property(x => x.Status).HasConversion<string>().HasMaxLength(20).IsRequired();
            e.Property(x => x.IsAdmin).HasDefaultValue(false);
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");
            e.Property(x => x.FriendKey).HasMaxLength(20);
            // Sprint #11: presence — DB persist (offline kullanıcılar için son görülme).
            e.Property(x => x.LastSeenAt);
            e.Property(x => x.ShareLastSeen).HasDefaultValue(true);
            e.Property(x => x.ShareReadReceipts).HasDefaultValue(true);

            e.HasIndex(x => x.Username).IsUnique();
            e.HasIndex(x => x.Email).IsUnique();
            e.HasIndex(x => x.FriendKey).IsUnique();
        });

        mb.Entity<UserAvatar>(e =>
        {
            e.ToTable("user_avatars");
            e.HasKey(x => x.UserId);
            e.Property(x => x.UserId).ValueGeneratedNever();
            e.HasOne<User>().WithOne().HasForeignKey<UserAvatar>(x => x.UserId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<AvatarKey>(e =>
        {
            e.ToTable("avatar_keys");
            e.HasKey(x => new { x.OwnerId, x.DeviceId });
            e.Property(x => x.Content).HasMaxLength(Contracts.AvatarLimits.MaxKey).IsRequired();
            e.HasOne<UserAvatar>().WithMany().HasForeignKey(x => x.OwnerId).OnDelete(DeleteBehavior.Cascade);
            e.HasOne<CryptoDevice>().WithMany().HasForeignKey(x => x.DeviceId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<Invitation>(e =>
        {
            e.ToTable("invitations");
            e.HasKey(x => x.Id);

            e.Property(x => x.TokenHash).HasMaxLength(64).IsRequired();        // SHA-256 hex (64 char)
            e.Property(x => x.Note).HasMaxLength(255);
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");

            e.HasIndex(x => x.TokenHash).IsUnique();
            e.HasIndex(x => x.IssuedByUserId);
            e.HasIndex(x => x.RedeemedByUserId);
        });

        mb.Entity<OtpCode>(e =>
        {
            e.ToTable("otp_codes");
            e.HasKey(x => x.Id);

            e.Property(x => x.CodeHash).HasMaxLength(64).IsRequired();
            e.Property(x => x.AttemptCount).HasDefaultValue(0);
            e.Property(x => x.Purpose).HasDefaultValue(OtpPurpose.VerifyEmail);
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");

            e.HasIndex(x => x.UserId);
            e.HasIndex(x => x.ExpiresAt);          // expired temizliği için
        });

        mb.Entity<AdminApproval>(e =>
        {
            e.ToTable("admin_approvals");
            e.HasKey(x => x.Id);

            e.Property(x => x.Decision).HasConversion<string>().HasMaxLength(20).IsRequired();
            e.Property(x => x.Reason).HasMaxLength(500);
            e.Property(x => x.DecidedAt).HasDefaultValueSql("now()");

            e.HasIndex(x => x.UserId);
            e.HasIndex(x => x.ApprovedByUserId);
        });

        mb.Entity<RefreshToken>(e =>
        {
            e.ToTable("refresh_tokens");
            e.HasKey(x => x.Id);

            e.Property(x => x.TokenHash).HasMaxLength(64).IsRequired();
            e.Property(x => x.RevokedReason).HasMaxLength(50);
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");

            e.Ignore(x => x.IsActive);              // computed property — DB'de kolon değil

            e.HasIndex(x => x.TokenHash).IsUnique();
            e.HasIndex(x => x.UserId);
            e.HasIndex(x => x.ExpiresAt);
            e.HasOne<UserSession>().WithMany().HasForeignKey(x => x.SessionId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<UserSession>(e =>
        {
            e.ToTable("user_sessions");
            e.HasKey(x => x.Id);
            e.Property(x => x.DeviceKey).HasMaxLength(44);
            e.Property(x => x.CloseReason).HasMaxLength(50);
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");
            e.HasOne<User>().WithMany().HasForeignKey(x => x.UserId).OnDelete(DeleteBehavior.Cascade);
            e.HasIndex(x => new { x.UserId, x.DeviceKey });
        });

        mb.Entity<RemovedDevice>(e =>
        {
            e.ToTable("removed_devices");
            e.HasKey(x => new { x.UserId, x.Curve25519Key });
            e.Property(x => x.Curve25519Key).HasMaxLength(44);
            e.Property(x => x.Ed25519Key).HasMaxLength(44).IsRequired();
            e.Property(x => x.RemovedAt).HasDefaultValueSql("now()");
            e.HasOne<User>().WithMany().HasForeignKey(x => x.UserId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<Message>(e =>
        {
            e.ToTable("messages");
            e.HasKey(x => x.Id);

            e.Property(x => x.Iv).IsRequired();
            e.Property(x => x.Ciphertext).IsRequired();
            e.Property(x => x.Tag).IsRequired();
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");

            // Sprint #14: ConversationId temel sorgu eksenidir.
            // Mesaj timeline (conv + tarih), sender filtresi sıkça gerekmez.
            e.HasIndex(x => new { x.ConversationId, x.CreatedAt });
            e.HasIndex(x => x.SenderId);
        });

        mb.Entity<MessageDelivery>(e =>
        {
            e.ToTable("message_deliveries");
            e.HasKey(x => x.Seq);
            e.Property(x => x.Seq).UseIdentityAlwaysColumn();
            e.Property(x => x.QueuedAt).HasDefaultValueSql("now()");
            e.HasIndex(x => new { x.MessageId, x.UserId, x.DeviceId }).IsUnique().AreNullsDistinct(false);
            e.HasIndex(x => new { x.UserId, x.Seq });
            e.HasOne<CryptoDevice>().WithMany().HasForeignKey(x => x.DeviceId).OnDelete(DeleteBehavior.Cascade);
            e.HasIndex(x => x.QueuedAt);
            e.HasOne<Message>().WithMany().HasForeignKey(x => x.MessageId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<Photo>(e =>
        {
            e.ToTable("photos");
            e.HasKey(x => x.Id);
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");
            e.HasIndex(x => new { x.UploaderId, x.MessageId }).IsUnique();
            e.HasIndex(x => x.MessageId);
            e.HasOne<Conversation>().WithMany().HasForeignKey(x => x.ConversationId).OnDelete(DeleteBehavior.Cascade);
            e.HasOne<User>().WithMany().HasForeignKey(x => x.UploaderId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<Conversation>(e =>
        {
            e.ToTable("conversations");
            e.HasKey(x => x.Id);

            e.Property(x => x.Type).HasConversion<string>().HasMaxLength(10).IsRequired();
            e.Property(x => x.Name).HasMaxLength(100);
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");

            e.HasIndex(x => x.LastActivityAt);
        });

        mb.Entity<ConversationMember>(e =>
        {
            e.ToTable("conversation_members");
            e.HasKey(x => new { x.ConversationId, x.UserId });

            e.Property(x => x.Role).HasConversion<string>().HasMaxLength(10).IsRequired();
            e.Property(x => x.JoinedAt).HasDefaultValueSql("now()");

            // Kullanıcının üye olduğu konuşmaları listeleme — chat list query
            e.HasIndex(x => new { x.UserId, x.LeftAt });
            // Conversation üyeleri listeleme
            e.HasIndex(x => x.ConversationId);
        });

        mb.Entity<PomodoroRoom>(e =>
        {
            e.ToTable("pomodoro_rooms");
            e.HasKey(x => x.ConversationId);
            e.Property(x => x.Phase).HasConversion<string>().HasMaxLength(12).IsRequired();
            e.HasIndex(x => x.PhaseEndsAt);
            e.HasOne<Conversation>().WithOne().HasForeignKey<PomodoroRoom>(x => x.ConversationId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<PomodoroSeat>(e =>
        {
            e.ToTable("pomodoro_seats");
            e.HasKey(x => new { x.ConversationId, x.UserId });
            e.HasIndex(x => x.UserId);
            e.Property(x => x.Goal).HasMaxLength(120);
            e.HasOne<PomodoroRoom>().WithMany().HasForeignKey(x => x.ConversationId).OnDelete(DeleteBehavior.Cascade);
            e.HasOne<User>().WithMany().HasForeignKey(x => x.UserId).OnDelete(DeleteBehavior.Cascade);
            e.HasOne<PomodoroTask>().WithMany().HasForeignKey(x => x.TaskId).OnDelete(DeleteBehavior.SetNull);
            e.HasOne<PomodoroCard>().WithMany().HasForeignKey(x => x.CardId).OnDelete(DeleteBehavior.SetNull);
            e.HasOne<PomodoroLesson>().WithMany().HasForeignKey(x => x.LessonId).OnDelete(DeleteBehavior.SetNull);
        });

        mb.Entity<PomodoroFocus>(e =>
        {
            e.ToTable("pomodoro_focus");
            e.HasKey(x => x.Id);
            e.Property(x => x.Id).UseIdentityAlwaysColumn();
            e.HasIndex(x => new { x.ConversationId, x.EndedAt });
            e.HasOne<PomodoroRoom>().WithMany().HasForeignKey(x => x.ConversationId).OnDelete(DeleteBehavior.Cascade);
            e.HasOne<User>().WithMany().HasForeignKey(x => x.UserId).OnDelete(DeleteBehavior.Cascade);
            e.HasOne<PomodoroLesson>().WithMany().HasForeignKey(x => x.LessonId).OnDelete(DeleteBehavior.SetNull);
        });

        mb.Entity<PomodoroCard>(e =>
        {
            e.ToTable("pomodoro_cards");
            e.HasKey(x => x.Id);
            e.HasIndex(x => new { x.ConversationId, x.State });
            e.HasIndex(x => x.RemindAt);
            e.Property(x => x.Title).HasMaxLength(120).IsRequired();
            e.Property(x => x.Note).HasMaxLength(1000);
            e.Property(x => x.Tags).HasDefaultValueSql("'{}'");
            e.Property(x => x.State).HasConversion<string>().HasMaxLength(8).IsRequired();
            e.HasOne<PomodoroRoom>().WithMany().HasForeignKey(x => x.ConversationId).OnDelete(DeleteBehavior.Cascade);
            e.HasOne<User>().WithMany().HasForeignKey(x => x.CreatedById).OnDelete(DeleteBehavior.SetNull);
            e.HasOne<User>().WithMany().HasForeignKey(x => x.AssigneeId).OnDelete(DeleteBehavior.SetNull);
        });

        mb.Entity<PomodoroVisit>(e =>
        {
            e.ToTable("pomodoro_visits");
            e.HasKey(x => x.Id);
            e.Property(x => x.Id).UseIdentityAlwaysColumn();
            e.HasIndex(x => new { x.ConversationId, x.LeftAt });
            e.HasOne<PomodoroRoom>().WithMany().HasForeignKey(x => x.ConversationId).OnDelete(DeleteBehavior.Cascade);
            e.HasOne<User>().WithMany().HasForeignKey(x => x.UserId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<PomodoroLevel>(e =>
        {
            e.ToTable("pomodoro_levels");
            e.HasKey(x => x.UserId);
            e.HasOne<User>().WithOne().HasForeignKey<PomodoroLevel>(x => x.UserId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<PomodoroDay>(e =>
        {
            e.ToTable("pomodoro_days");
            e.HasKey(x => new { x.UserId, x.Day });
            e.HasOne<User>().WithMany().HasForeignKey(x => x.UserId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<PomodoroWeek>(e =>
        {
            e.ToTable("pomodoro_weeks");
            e.HasKey(x => new { x.ConversationId, x.Monday });
            e.HasOne<PomodoroRoom>().WithMany().HasForeignKey(x => x.ConversationId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<PomodoroLesson>(e =>
        {
            e.ToTable("pomodoro_lessons");
            e.HasKey(x => x.Id);
            e.HasIndex(x => x.UserId);
            e.Property(x => x.Name).HasMaxLength(60).IsRequired();
            e.HasOne<User>().WithMany().HasForeignKey(x => x.UserId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<PomodoroTask>(e =>
        {
            e.ToTable("pomodoro_tasks");
            e.HasKey(x => x.Id);
            e.HasIndex(x => x.UserId);
            e.Property(x => x.Text).HasMaxLength(120).IsRequired();
            e.HasOne<User>().WithMany().HasForeignKey(x => x.UserId).OnDelete(DeleteBehavior.Cascade);
            e.HasOne<PomodoroLesson>().WithMany().HasForeignKey(x => x.LessonId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<PomodoroLessonDay>(e =>
        {
            e.ToTable("pomodoro_lesson_days");
            e.HasKey(x => new { x.LessonId, x.Day });
            e.HasOne<PomodoroLesson>().WithMany().HasForeignKey(x => x.LessonId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<PomodoroSession>(e =>
        {
            e.ToTable("pomodoro_sessions");
            e.HasKey(x => x.Id);
            e.HasIndex(x => new { x.ConversationId, x.StartsAt });
            e.HasIndex(x => x.StartsAt).HasFilter("NOT \"Reminded\"");
            e.HasOne<PomodoroRoom>().WithMany().HasForeignKey(x => x.ConversationId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<PomodoroSessionVote>(e =>
        {
            e.ToTable("pomodoro_session_votes");
            e.HasKey(x => new { x.SessionId, x.UserId });
            e.HasOne<PomodoroSession>().WithMany().HasForeignKey(x => x.SessionId).OnDelete(DeleteBehavior.Cascade);
            e.HasOne<User>().WithMany().HasForeignKey(x => x.UserId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<Friendship>(e =>
        {
            e.ToTable("friendships");
            e.HasKey(x => x.Id);

            e.Property(x => x.Status).HasConversion<string>().HasMaxLength(20).IsRequired();
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");

            e.HasIndex(x => new { x.RequesterId, x.AddresseeId });
            e.HasIndex(x => new { x.AddresseeId, x.RequesterId });
            e.HasIndex(x => x.Status);
        });

        mb.Entity<FriendCode>(e =>
        {
            e.ToTable("friend_codes");
            e.HasKey(x => x.Id);

            e.Property(x => x.CodeHash).HasMaxLength(64).IsRequired();
            e.Property(x => x.Kind).HasConversion<string>().HasMaxLength(10).IsRequired();
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");

            e.HasIndex(x => x.CodeHash).IsUnique();
            e.HasIndex(x => new { x.IssuerId, x.Kind });
            e.HasIndex(x => x.ExpiresAt);
        });

        mb.Entity<UserDeviceToken>(e =>
        {
            e.ToTable("user_device_tokens");
            e.HasKey(x => x.Id);

            e.Property(x => x.FcmToken).HasMaxLength(512).IsRequired();
            e.Property(x => x.Platform).HasConversion<string>().HasMaxLength(20).IsRequired();
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");
            e.Property(x => x.LastSeenAt).HasDefaultValueSql("now()");

            e.HasIndex(x => x.UserId);
            // Aynı token aynı user'da bir kez (FCM aynı cihaza aynı token verir,
            // app yeniden yüklendiğinde token rotate olur — eski silinir).
            e.HasIndex(x => x.FcmToken).IsUnique();
            e.HasOne<UserSession>().WithMany().HasForeignKey(x => x.SessionId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<CryptoDevice>(e =>
        {
            e.ToTable("crypto_devices");
            e.HasKey(x => x.Id);

            e.Property(x => x.Curve25519Key).HasMaxLength(44).IsRequired();
            e.Property(x => x.Ed25519Key).HasMaxLength(44).IsRequired();
            e.Property(x => x.Label).HasMaxLength(60).IsRequired();
            e.Property(x => x.Signature).HasMaxLength(88);
            e.Property(x => x.ApprovedByEd25519).HasMaxLength(44);
            e.Property(x => x.ApprovalSignature).HasMaxLength(88);
            e.Property(x => x.FallbackKeyId).HasMaxLength(32);
            e.Property(x => x.FallbackKey).HasMaxLength(44);
            e.Property(x => x.FallbackKeySignature).HasMaxLength(88);
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");
            e.Property(x => x.LastSeenAt).HasDefaultValueSql("now()");

            e.HasOne<User>().WithMany().HasForeignKey(x => x.UserId).OnDelete(DeleteBehavior.Cascade);
            e.HasIndex(x => x.UserId);
            e.HasIndex(x => x.Curve25519Key).IsUnique();
        });

        mb.Entity<OneTimeKey>(e =>
        {
            e.ToTable("one_time_keys");
            e.HasKey(x => x.Id);

            e.Property(x => x.KeyId).HasMaxLength(32).IsRequired();
            e.Property(x => x.Key).HasMaxLength(44).IsRequired();
            e.Property(x => x.Signature).HasMaxLength(88).IsRequired();
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");

            e.HasOne<CryptoDevice>().WithMany().HasForeignKey(x => x.DeviceId).OnDelete(DeleteBehavior.Cascade);
            e.HasIndex(x => new { x.DeviceId, x.KeyId }).IsUnique();
            e.HasIndex(x => new { x.DeviceId, x.CreatedAt });
        });

        mb.Entity<MlsGroup>(e =>
        {
            e.ToTable("mls_groups");
            e.HasKey(x => x.ConversationId);
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");
            e.HasOne<Conversation>().WithOne().HasForeignKey<MlsGroup>(x => x.ConversationId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<MlsKeyPackage>(e =>
        {
            e.ToTable("mls_key_packages");
            e.HasKey(x => x.Seq);
            e.Property(x => x.Seq).UseIdentityAlwaysColumn();
            e.Property(x => x.PackageId).HasMaxLength(100).IsRequired();
            e.Property(x => x.Content).IsRequired();
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");
            e.HasIndex(x => new { x.DeviceId, x.PackageId }).IsUnique();
            e.HasOne<CryptoDevice>().WithMany().HasForeignKey(x => x.DeviceId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<MlsMember>(e =>
        {
            e.ToTable("mls_members");
            e.HasKey(x => new { x.ConversationId, x.Curve25519Key });
            e.Property(x => x.Curve25519Key).HasMaxLength(44);
            e.HasIndex(x => x.DeviceId);
            e.HasOne<MlsGroup>().WithMany().HasForeignKey(x => x.ConversationId).OnDelete(DeleteBehavior.Cascade);
            // Cihaz silinince satır kalır: anahtarı ağaçtan çıkarılana kadar grup beklemelidir.
            e.HasOne<CryptoDevice>().WithMany().HasForeignKey(x => x.DeviceId).OnDelete(DeleteBehavior.SetNull);
        });

        mb.Entity<MlsCommit>(e =>
        {
            e.ToTable("mls_commits");
            e.HasKey(x => x.Id);
            e.Property(x => x.SenderCurve25519).HasMaxLength(44).IsRequired();
            e.Property(x => x.Content).IsRequired();
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");
            e.HasIndex(x => new { x.ConversationId, x.Generation, x.Epoch }).IsUnique();
            e.HasIndex(x => x.CreatedAt);
            e.HasOne<MlsGroup>().WithMany().HasForeignKey(x => x.ConversationId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<MlsWelcome>(e =>
        {
            e.ToTable("mls_welcomes");
            e.HasKey(x => x.Id);
            e.Property(x => x.Content).IsRequired();
            e.Property(x => x.CreatedAt).HasDefaultValueSql("now()");
            e.HasIndex(x => x.ConversationId);
            e.HasOne<MlsGroup>().WithMany().HasForeignKey(x => x.ConversationId).OnDelete(DeleteBehavior.Cascade);
        });

        mb.Entity<MlsWelcomeTarget>(e =>
        {
            e.ToTable("mls_welcome_targets");
            e.HasKey(x => new { x.WelcomeId, x.DeviceId });
            e.HasIndex(x => x.DeviceId);
            e.HasOne<MlsWelcome>().WithMany().HasForeignKey(x => x.WelcomeId).OnDelete(DeleteBehavior.Cascade);
            e.HasOne<CryptoDevice>().WithMany().HasForeignKey(x => x.DeviceId).OnDelete(DeleteBehavior.Cascade);
        });
    }
}
