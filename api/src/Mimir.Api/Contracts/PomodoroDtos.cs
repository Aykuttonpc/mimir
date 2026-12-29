using System.ComponentModel.DataAnnotations;

namespace Mimir.Api.Contracts;

// Süreler "kalan saniye" olarak gider: telefonların saati birbirinden farklı olsa da sayaç aynı görünür.
public record PomodoroStateDto(
    Guid ConversationId,
    string Phase,                       // "Idle" | "Focus" | "ShortBreak" | "LongBreak"
    int Round,
    int RoundsPerSet,
    int StopAfterRound,
    int SecondsLeft,
    int PhaseSeconds,
    bool Paused,
    int FocusMinutes,
    int ShortBreakMinutes,
    int LongBreakMinutes,
    bool CanManage,
    bool IsAdmin,
    bool Seated,
    List<PomodoroSeatDto> Seats,
    List<PomodoroRaceDto> Race,
    int GroupSeconds,
    int WeeklyGoalMinutes,
    PomodoroChampionDto? Champion,
    List<PomodoroFeedDto> Feed,
    List<PomodoroMemberDto> Members,
    PomodoroLevelsDto Levels,
    PomodoroLessonsDto Lessons,
    bool AskGoal,                       // Tur başladı, bana hedefim sorulmalı
    Guid? GoalCardId,                   // Bu turun hedefi ortak panodaysa
    int DueCards,                       // Üstümdeki, günü gelmiş ama bitmemiş kartlar
    PomodoroMusicDto? Music             // Odada çalan video; yoksa null
);

public record PomodoroSeatDto(Guid UserId, string Username, string? Goal, bool? GoalDone, bool InCall, int TodaySeconds);
public record PomodoroRaceDto(Guid UserId, string Username, int Seconds, int Rounds, int StreakDays, bool Seated);
public record PomodoroChampionDto(string Username, int Seconds);
public record PomodoroSessionDto(Guid Id, long AtMs, int Rounds, List<string> Joining, bool Mine);
public record PomodoroCalendarDto(List<PomodoroSessionDto> Sessions);
public record PomodoroMusicDto(string VideoId, long PositionMs, bool Paused, string By);
public record PomodoroMusicRequest([Required, RegularExpression("^(play|pause|resume|stop)$")] string Action, [RegularExpression("^[A-Za-z0-9_-]{11}$")] string? VideoId = null, [Range(0, 360000)] int Seconds = 0);
public record PomodoroFeedDto(long AtMs, string Text);
public record PomodoroMemberDto(Guid UserId, string Username, bool IsAdmin, bool CanRunTimer);

/// <summary> Grup arkadaşlarının yalnızca seviyesi ve serisi görünür; hedef ve rozet kişinin kendisine gider. </summary>
public record PomodoroLevelsDto(
    PomodoroMyLevelDto Mine,
    List<PomodoroMemberLevelDto> Members,
    int WeekGoalMinutes,                // Bu haftanın bonus hedefi; hafta içinde küçülmez
    bool WeekDone,
    int WeekBonus,
    List<PomodoroTierDto> Ladder
);
public record PomodoroMyLevelDto(
    int Level,
    int Points,
    int LevelPoints,
    int? NextPoints,                    // Son kademede null
    int TodaySeconds,
    int GoalMinutes,
    int GoalBonus,
    bool GoalDone,
    int? TomorrowGoalMinutes,           // Yalnızca yarın değişecekse dolu
    int StreakDays,
    int BestStreakDays,
    List<PomodoroBadgeDto> Badges
);
public record PomodoroMemberLevelDto(Guid UserId, int Level, int StreakDays);
public record PomodoroTierDto(string Name, string Icon, int Points);
public record PomodoroBadgeDto(string Icon, string Name, string Text, bool Earned);
public record PomodoroDailyGoalRequest([Range(0, 600)] int Minutes);

/// <summary> Kişinin kendi listesi; başka hiçbir üyenin yanıtında yer almaz. </summary>
public record PomodoroLessonsDto(
    List<PomodoroLessonDto> Items,
    List<PomodoroTaskDto> Tasks,        // Önce bitmeyenler, sonra en son bitenden başlayarak bitenler
    Guid? LessonId,                     // Bu odada süren odağın yazıldığı ders
    Guid? TaskId,                       // Bu turun hedefi listeden seçildiyse
    int MaxLessons,
    int MaxTasks
);
public record PomodoroLessonDto(Guid Id, string Name, int WeekSeconds, int TotalSeconds);
public record PomodoroTaskDto(Guid Id, Guid? LessonId, string Text, bool Done);
public record PomodoroLessonRequest([Required, StringLength(60)] string Name);
public record PomodoroTaskRequest([Required, StringLength(120)] string Text, Guid? LessonId = null);
public record PomodoroTaskDoneRequest(bool Done);
/// <summary> Boş ders, derse bağlı olmayan hedefler demektir. </summary>
public record PomodoroClearTasksRequest(Guid? LessonId = null);
public record PomodoroPickLessonRequest(Guid? LessonId = null);

/// <summary> Grubun ortak panosu; kartları bütün üyeler görür. </summary>
public record PomodoroBoardDto(
    List<PomodoroCardDto> Cards,        // Açıklar önceliğe göre, sonra son bitenler
    int DoneCount,
    int CardBonus,
    int CardMinutes,                    // Puan için kartta geçmesi gereken odak
    int CardsPerDay,
    List<string> Tags                   // Bu panoda kullanılan etiketler
);
public record PomodoroCardDto(
    Guid Id,
    string Title,
    string? Note,
    string State,                       // "Backlog" | "Todo" | "Doing" | "Done"
    int Priority,
    Guid? AssigneeId,
    string? Assignee,
    int FocusSeconds,
    bool CanDelete,
    DateOnly? DueOn,                    // Bitirme günü
    List<string> Tags
);
public record PomodoroCardRequest(
    [Required, StringLength(120)] string Title,
    [StringLength(1000)] string? Note = null,
    [Required] string State = "Todo",
    [Range(1, 3)] int Priority = 2,
    Guid? AssigneeId = null,
    DateOnly? DueOn = null,
    List<string>? Tags = null           // Boş bırakılırsa etiketler değişmez; eski uygulama bu alanı göndermez
);
public record PomodoroCardMoveRequest([Required] string State);

public record PomodoroLogbookDto(string Month, bool Earlier, bool Later, List<PomodoroLogSessionDto> Sessions);
public record PomodoroLogSessionDto(long StartMs, long EndMs, bool Live, List<PomodoroLogPersonDto> People);
/// <summary> Done: o oturumda panodan bitirdiği kartlar. </summary>
public record PomodoroLogPersonDto(Guid UserId, string Username, int StaySeconds, int FocusSeconds, int Rounds, List<string> Done);

public record PomodoroSettingsRequest(
    [Range(1, 180)] int FocusMinutes,
    [Range(1, 60)] int ShortBreakMinutes,
    [Range(1, 90)] int LongBreakMinutes,
    [Range(2, 12)] int RoundsPerSet,
    [Range(0, 100_000)] int WeeklyGoalMinutes,
    bool RestartPhase = false           // Süren tur ya da mola yeni süreyle baştan sayılsın
);
/// <summary> Listeden seçilen hedefte metin sunucudaki satırdan alınır. </summary>
public record PomodoroGoalRequest(
    [StringLength(120)] string? Goal,
    Guid? TaskId = null,
    Guid? CardId = null,
    bool AddCard = false,               // Yazılan hedef ortak panoya da kart olur
    bool None = false                   // "Hedefim yok"
);
public record PomodoroGoalResultRequest(bool Done);
public record PomodoroSessionRequest(long AtMs, [Range(1, 24)] int Rounds);
public record PomodoroVoteRequest(bool Joining);
public record PomodoroManagerRequest(bool CanRunTimer);
public record PomodoroCheerRequest([Required] string Emoji);

public record PomodoroChangedEvent(Guid ConversationId);
public record PomodoroCheerEvent(Guid ConversationId, Guid UserId, string Username, string Emoji);
/// <summary> Bildirim metni; aynısı push ile uyanan telefona da verilir. </summary>
public record RoomNoticeDto(Guid ConversationId, string Kind, string Title, string Text, long AtMs);

public record GroupCallParticipantDto(Guid UserId, string Username, Guid SessionId, bool Muted, bool Camera, bool Screen);
public record GroupCallStateDto(Guid ConversationId, List<GroupCallParticipantDto> Participants);
/// <summary> Arkadaşın arıyor. Arayan vazgeçince, yanıt gelince ya da süre dolunca `CallSettled` gelir. </summary>
public record CallRingingEvent(Guid ConversationId, Guid CallerId, string CallerUsername, long AtMs);
/// <summary> Reason: answered (öteki cihaz açtı), declined, missed, cancelled, ended. </summary>
public record CallSettledEvent(Guid ConversationId, string Reason);
public record GroupCallBeatRequest(bool Muted, bool Camera = false, bool Screen = false);
public record GroupCallSignalRequest(Guid ToSessionId, [Required] string Payload);
public record GroupCallSignalEvent(Guid ConversationId, Guid FromUserId, Guid FromSessionId, Guid ToSessionId, string Payload);
