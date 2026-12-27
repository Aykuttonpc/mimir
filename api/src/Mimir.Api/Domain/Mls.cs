namespace Mimir.Api.Domain;

/// <summary>
/// Şifreli grubun sırası (ADR-028). Satır varsa grup şifrelidir ve düz mesaj kabul edilmez.
/// </summary>
public class MlsGroup
{
    public Guid ConversationId { get; set; }

    /// <summary> Grup baştan kurulunca artar. 0: grup şifreli açıldı, anahtarı henüz kurulmadı. </summary>
    public int Generation { get; set; }

    /// <summary> Son kabul edilen commit'in açtığı dönem. </summary>
    public long Epoch { get; set; }

    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
}

/// <summary> Cihazın gruplara eklenirken kullanılan anahtar paketi; içeriğini yalnızca istemciler doğrular. </summary>
public class MlsKeyPackage
{
    public long Seq { get; set; }
    public Guid DeviceId { get; set; }

    public string PackageId { get; set; } = null!;
    public string Content { get; set; } = null!;

    /// <summary> Tek kullanımlıklar bitince verilen yedek; verilince silinmez, cihaz başına bir tanedir. </summary>
    public bool LastResort { get; set; }

    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
}

/// <summary>
/// Grup ağacındaki bir cihaz. `DeviceId` boşsa cihaz rehberden silinmiştir ama anahtarı hâlâ
/// ağaçtadır; bir commit onu çıkarana kadar grup yeni mesaj almaz.
/// </summary>
public class MlsMember
{
    public Guid ConversationId { get; set; }
    public string Curve25519Key { get; set; } = null!;

    public Guid UserId { get; set; }
    public Guid? DeviceId { get; set; }

    /// <summary> Cihazın geçtiğini bildirdiği son dönem; commit'ler buna göre silinir. </summary>
    public long AckedEpoch { get; set; }

    /// <summary> Cihaz durumunu yitirdi, yeniden eklenmeyi bekliyor. </summary>
    public bool Rejoining { get; set; }
}

/// <summary> `Epoch` üstüne kurulduğu dönemdir; dönem başına tek commit olur. </summary>
public class MlsCommit
{
    /// <summary> İstemcinin ürettiği kimlik: cevabı kaybolan gönderim yinelenebilir. </summary>
    public Guid Id { get; set; }

    public Guid ConversationId { get; set; }
    public int Generation { get; set; }
    public long Epoch { get; set; }
    public Guid SenderId { get; set; }
    public string SenderCurve25519 { get; set; } = null!;

    public string Content { get; set; } = null!;
    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
}

/// <summary> Eklenen cihazlara giden davet; `CommitId` onu doğuran commit'tir. </summary>
public class MlsWelcome
{
    public Guid Id { get; set; } = Guid.NewGuid();
    public Guid ConversationId { get; set; }
    public int Generation { get; set; }

    /// <summary> Davetle girilen dönem. </summary>
    public long Epoch { get; set; }

    public string Content { get; set; } = null!;
    public DateTime CreatedAt { get; set; } = DateTime.UtcNow;
}

public class MlsWelcomeTarget
{
    public Guid WelcomeId { get; set; }
    public Guid DeviceId { get; set; }
}
