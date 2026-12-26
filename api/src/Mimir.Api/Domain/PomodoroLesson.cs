namespace Mimir.Api.Domain;

/// <summary> Kişinin dersi. Odaya değil kişiye bağlıdır; grup arkadaşlarına gösterilmez. </summary>
public class PomodoroLesson
{
    public Guid Id { get; set; } = Guid.NewGuid();
    public Guid UserId { get; set; }
    public string Name { get; set; } = null!;
    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
}

/// <summary> Listedeki hedef; dersi olmayabilir. Bitince silinmez, tikli durur. </summary>
public class PomodoroTask
{
    public Guid Id { get; set; } = Guid.NewGuid();
    public Guid UserId { get; set; }
    public Guid? LessonId { get; set; }
    public string Text { get; set; } = null!;
    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
    public DateTime? DoneAt { get; set; }
}

/// <summary> Dersin bir günü (Türkiye saati). Odak defteri grupla silinir, bu kalır. </summary>
public class PomodoroLessonDay
{
    public Guid LessonId { get; set; }
    public DateOnly Day { get; set; }
    public int Seconds { get; set; }
}
