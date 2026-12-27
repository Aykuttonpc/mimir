using Mimir.Api.Contracts;
using Mimir.Api.Domain;

namespace Mimir.Api.Services.Pomodoro;

/// <summary> Seviye kuralları: bir odak dakikası bir puandır. Açıklaması docs/adr/029. </summary>
public static class LevelRules
{
    // Gece açık unutulan oda seviye atlatmasın.
    public const int DayCap = 12 * 3600;
    public const int StreakSeconds = 15 * 60;
    public const int MinGoal = 15;
    public const int WeekBonus = 60;
    /// <summary> Grup bonusu için o hafta odada en az bu kadar çalışılır. </summary>
    public const int WeekShareSeconds = 25 * 60;

    /// <summary> Panodan biten kart; boş kart açıp kapatmak kazandırmasın diye üzerinde çalışılmış olması gerekir. </summary>
    public const int CardBonus = 10;
    public const int CardSeconds = 10 * 60;
    public const int CardsPerDay = 5;

    public static readonly List<PomodoroTierDto> Ladder =
    [
        new("Yolcu", "gemi", 0),
        new("Kürekçi", "gemi", 100),
        new("Ateş bekçisi", "ates", 300),
        new("Demirci", "cekic", 700),
        new("Boynuz çalan", "boynuz", 1_500),
        new("Kuzgun yoldaşı", "kuzgun", 3_000),
        new("Rün ustası", "kuzgun", 6_000),
        new("Kuyu bekçisi", "kuyu", 11_000),
        new("Mimir'in dostu", "kuyu", 18_000),
        new("Bilge göz", "goz", 30_000),
    ];

    /// <summary> 1'den başlar. </summary>
    public static int LevelOf(int points) => Ladder.FindLastIndex(t => points >= t.Points) + 1;

    public static int GoalBonus(int goalMinutes) => goalMinutes / 5;

    public static List<PomodoroBadgeDto> Badges(PomodoroLevel p) =>
    [
        new("ates", "İlk kıvılcım", "Bir günde 25 dakika odaklan", p.BestDaySeconds >= 25 * 60),
        new("gemi", "Uzun sefer", "Bir günde 4 saat odaklan", p.BestDaySeconds >= 4 * 3600),
        new("cekic", "Demir irade", "7 gün üst üste çalış", p.BestStreak >= 7),
        new("goz", "Uyumayan göz", "30 gün üst üste çalış", p.BestStreak >= 30),
        new("kuzgun", "Huginn ile Muninn", "Günlük hedefini 10 kez tamamla", p.GoalDays >= 10),
        new("boynuz", "Gjallarhorn", "Grubunla haftalık hedefi tamamla", p.WeekBonuses > 0),
        new("kuyu", "Kuyudan bir yudum", "Toplam 100 saat odaklan", p.TotalSeconds >= 100 * 3600),
    ];
}
