namespace Mimir.Api.Domain;

public enum CardState { Backlog, Todo, Doing, Done }

/// <summary> Grubun ortak panosundaki iş; bütün üyeler görür ve taşır. </summary>
public class PomodoroCard
{
    public Guid Id { get; set; } = Guid.NewGuid();
    public Guid ConversationId { get; set; }
    public Guid? CreatedById { get; set; }
    public Guid? AssigneeId { get; set; }
    public string Title { get; set; } = null!;
    public string? Note { get; set; }
    public CardState State { get; set; }
    /// <summary> 1 en acil, 3 en az acil. </summary>
    public int Priority { get; set; } = 2;
    /// <summary> Bitirme günü, Türkiye takvimiyle. </summary>
    public DateOnly? DueOn { get; set; }
    public List<string> Tags { get; set; } = [];
    /// <summary> Hatırlatılacağı an; hatırlatılınca boşalır. </summary>
    public DateTime? RemindAt { get; set; }
    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
    public DateTime? DoneAt { get; set; }
    /// <summary> Tur hedefi olarak seçiliyken geçen odak süresi. </summary>
    public int FocusSeconds { get; set; }
    /// <summary> Geri açılıp yeniden bitirilen kart ikinci kez puan vermez. </summary>
    public bool Rewarded { get; set; }
}

/// <summary> Biten bir oturuş: kayıt defteri odada geçen süreyi buradan okur. </summary>
public class PomodoroVisit
{
    public long Id { get; set; }
    public Guid ConversationId { get; set; }
    public Guid UserId { get; set; }
    public DateTime JoinedAt { get; set; }
    public DateTime LeftAt { get; set; }
}
