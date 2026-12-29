namespace Mimir.Api.Domain;

public enum PomodoroPhase { Idle, Focus, ShortBreak, LongBreak }

/// <summary> Pomodoro grubunun ortak sayacı; grup başına bir satır. </summary>
public class PomodoroRoom
{
    public Guid ConversationId { get; set; }
    public int FocusMinutes { get; set; } = 25;
    public int ShortBreakMinutes { get; set; } = 5;
    public int LongBreakMinutes { get; set; } = 15;
    /// <summary> Kaç turda bir uzun mola verilir. </summary>
    public int RoundsPerSet { get; set; } = 4;

    public PomodoroPhase Phase { get; set; }
    public int Round { get; set; }
    public DateTime PhaseStartedAt { get; set; } = DateTime.UtcNow;
    /// <summary> Çalışan evrenin bitişi; durakta ve boşta null. </summary>
    public DateTime? PhaseEndsAt { get; set; }
    public int? PausedSecondsLeft { get; set; }

    public int WeeklyGoalMinutes { get; set; }
    /// <summary> Takvimden başlatılan oturumda sayaç bu turdan sonra durur; 0 ise durmaz. </summary>
    public int StopAfterRound { get; set; }
}

/// <summary> Odada oturan üye. Ekran kapalıyken de sürer; uzun süre ses çıkmazsa kalkmış sayılır. </summary>
public class PomodoroSeat
{
    public Guid ConversationId { get; set; }
    public Guid UserId { get; set; }
    public DateTime JoinedAt { get; set; } = DateTime.UtcNow;
    public DateTime LastSeenAt { get; set; } = DateTime.UtcNow;
    /// <summary> Bu andan önceki odak süresi deftere yazılmıştır. </summary>
    public DateTime CountedFrom { get; set; } = DateTime.UtcNow;
    public string? Goal { get; set; }
    public bool? GoalDone { get; set; }
    /// <summary> Hedef kişinin listesinden seçildiyse oradaki satır. </summary>
    public Guid? TaskId { get; set; }
    /// <summary> Hedef ortak panodaysa oradaki kart. </summary>
    public Guid? CardId { get; set; }
    /// <summary> Bu tur için "hedefim yok" dedi; yeniden sorulmaz. </summary>
    public bool NoGoal { get; set; }
    /// <summary> Süren odağın yazılacağı ders; yalnızca sahibine gösterilir. </summary>
    public Guid? LessonId { get; set; }
}

/// <summary> Odak defteri: yarış, seri ve grup hedefi buradan toplanır. </summary>
public class PomodoroFocus
{
    public long Id { get; set; }
    public Guid ConversationId { get; set; }
    public Guid UserId { get; set; }
    public DateTime EndedAt { get; set; }
    public int Seconds { get; set; }
    /// <summary> Turun sonuna kadar kalındı. </summary>
    public bool Completed { get; set; }
    public Guid? LessonId { get; set; }
}

/// <summary> Takvimdeki oturum. Saati gelince yalnızca hatırlatır; sayacı yönetici başlatır (docs/adr/037). </summary>
public class PomodoroSession
{
    public Guid Id { get; set; } = Guid.NewGuid();
    public Guid ConversationId { get; set; }
    public DateTime StartsAt { get; set; }
    public int Rounds { get; set; }
    public bool Reminded { get; set; }
}

public class PomodoroSessionVote
{
    public Guid SessionId { get; set; }
    public Guid UserId { get; set; }
}
