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
    PomodoroPlanDto? Plan,
    List<PomodoroFeedDto> Feed,
    List<PomodoroMemberDto> Members
);

public record PomodoroSeatDto(Guid UserId, string Username, string? Goal, bool? GoalDone, bool InCall, int TodaySeconds);
public record PomodoroRaceDto(Guid UserId, string Username, int Seconds, int Rounds, int StreakDays, bool Seated);
public record PomodoroChampionDto(string Username, int Seconds);
public record PomodoroPlanDto(long AtMs, int Rounds, List<string> Joining, bool Mine);
public record PomodoroFeedDto(long AtMs, string Text);
public record PomodoroMemberDto(Guid UserId, string Username, bool IsAdmin, bool CanRunTimer);

public record PomodoroSettingsRequest(
    [Range(1, 180)] int FocusMinutes,
    [Range(1, 60)] int ShortBreakMinutes,
    [Range(1, 90)] int LongBreakMinutes,
    [Range(2, 12)] int RoundsPerSet,
    [Range(0, 100_000)] int WeeklyGoalMinutes
);
public record PomodoroGoalRequest([StringLength(120)] string? Goal);
public record PomodoroGoalResultRequest(bool Done);
public record PomodoroPlanRequest(long AtMs, [Range(1, 24)] int Rounds);
public record PomodoroVoteRequest(bool Joining);
public record PomodoroManagerRequest(bool CanRunTimer);
public record PomodoroCheerRequest([Required] string Emoji);

public record PomodoroChangedEvent(Guid ConversationId);
public record PomodoroCheerEvent(Guid ConversationId, Guid UserId, string Username, string Emoji);
/// <summary> Bildirim metni; aynısı push ile uyanan telefona da verilir. </summary>
public record RoomNoticeDto(Guid ConversationId, string Kind, string Title, string Text, long AtMs);

public record GroupCallParticipantDto(Guid UserId, string Username, Guid SessionId, bool Muted, bool Camera, bool Screen);
public record GroupCallStateDto(Guid ConversationId, List<GroupCallParticipantDto> Participants);
public record GroupCallBeatRequest(bool Muted, bool Camera = false, bool Screen = false);
public record GroupCallSignalRequest(Guid ToSessionId, [Required] string Payload);
public record GroupCallSignalEvent(Guid ConversationId, Guid FromUserId, Guid FromSessionId, Guid ToSessionId, string Payload);
