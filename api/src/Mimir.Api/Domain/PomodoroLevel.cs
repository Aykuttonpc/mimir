namespace Mimir.Api.Domain;

/// <summary> Kişinin bütün odalardaki toplamı. Sayılar <see cref="PomodoroDay"/> satırlarından yeniden hesaplanır. </summary>
public class PomodoroLevel
{
    public Guid UserId { get; set; }
    public int Points { get; set; }
    public int TotalSeconds { get; set; }
    public int BestDaySeconds { get; set; }
    public int GoalDays { get; set; }
    public int Streak { get; set; }
    public int BestStreak { get; set; }
    public DateOnly? StreakEnd { get; set; }

    /// <summary> <see cref="GoalFrom"/> gününden başlayarak geçerli günlük hedef; 0 ise yok. </summary>
    public int GoalMinutes { get; set; }
    public DateOnly GoalFrom { get; set; }
    public int PreviousGoalMinutes { get; set; }

    /// <summary> Grup bonusu alınan son haftanın pazartesisi; kaç grupta olursa olsun haftada bir. </summary>
    public DateOnly? WeekBonusOn { get; set; }
    public int WeekBonuses { get; set; }

    /// <summary> Puana çevrilmiş son odak kaydı ve bittiği an; aynı süre iki odadan sayılmasın diye. </summary>
    public long CountedId { get; set; }
    public DateTime CountedUntil { get; set; }
}

/// <summary> Kişinin bir günü (Türkiye saati). Grup silinse de kalır, seviye geri gitmez. </summary>
public class PomodoroDay
{
    public Guid UserId { get; set; }
    public DateOnly Day { get; set; }
    public int Seconds { get; set; }
    public int GoalMinutes { get; set; }
    public bool GoalMet { get; set; }
    public int Bonus { get; set; }
    /// <summary> O gün puan getiren kart sayısı. </summary>
    public int Cards { get; set; }
}

/// <summary> Grubun haftası: bonus, hafta içinde küçültülen hedefe değil buradaki hedefe bakar. </summary>
public class PomodoroWeek
{
    public Guid ConversationId { get; set; }
    public DateOnly Monday { get; set; }
    public int GoalMinutes { get; set; }
    public bool Met { get; set; }
}
