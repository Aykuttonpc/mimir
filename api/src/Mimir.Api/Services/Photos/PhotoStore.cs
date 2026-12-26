using System.Linq.Expressions;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Data;
using Mimir.Api.Domain;

namespace Mimir.Api.Services.Photos;

/// <summary> Şifreli fotoğraf dosyaları. Dosya adı her zaman sunucunun ürettiği kimliktir. </summary>
public class PhotoStore
{
    /// <summary> İstemcinin 2 MB'lık sınırı ile şifrelemenin eklediği 40 bayt. </summary>
    public const int MaxBytes = 2 * 1024 * 1024 + 40;

    /// <summary> Bir kişinin teslim bekleyen fotoğraflarının toplamı. </summary>
    public const long MaxWaitingBytes = 200L * 1024 * 1024;

    private const string Partial = ".part";

    // Dosya, kaydından önce yazılır; bu süre dolmadan kayıtsız dosyaya yetim denmez.
    private static readonly TimeSpan FileGrace = TimeSpan.FromHours(1);
    private static readonly TimeSpan MessageGrace = TimeSpan.FromHours(24);

    private readonly string _directory;
    private readonly long _minFreeBytes;
    private readonly ILogger<PhotoStore> _logger;

    public PhotoStore(IConfiguration config, ILogger<PhotoStore> logger)
    {
        _directory = config["Photos:Directory"] is { Length: > 0 } path
            ? path
            : Path.Combine(Path.GetTempPath(), "mimir-fotograflar");
        _minFreeBytes = config.GetValue("Photos:MinFreeBytes", 5L * 1024 * 1024 * 1024);
        _logger = logger;
    }

    private string PathOf(Guid id) => Path.Combine(_directory, id.ToString("N"));

    /// <summary> Veritabanı aynı diski kullanır: fotoğraflar onu yazamaz hâle getirmemeli. </summary>
    public bool HasRoom()
    {
        Directory.CreateDirectory(_directory);
        return new DriveInfo(_directory).AvailableFreeSpace > _minFreeBytes;
    }

    /// <summary> Gövdeyi diske akıtır. Bildirilenden kısa ya da uzun gelen gövde saklanmaz. </summary>
    public async Task<bool> WriteAsync(Guid id, Stream body, int size, CancellationToken ct)
    {
        var partial = PathOf(id) + Partial;
        try
        {
            await using (var file = new FileStream(partial, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                var buffer = new byte[32 * 1024];
                var total = 0;
                int read;
                while ((read = await body.ReadAsync(buffer, ct)) > 0)
                {
                    if ((total += read) > size) return false;
                    await file.WriteAsync(buffer.AsMemory(0, read), ct);
                }
                if (total != size) return false;
            }
            File.Move(partial, PathOf(id));
            return true;
        }
        finally
        {
            File.Delete(partial);
        }
    }

    public FileStream? Open(Guid id)
    {
        try
        {
            return new FileStream(PathOf(id), FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete,
                bufferSize: 32 * 1024, FileOptions.Asynchronous | FileOptions.SequentialScan);
        }
        catch (Exception ex) when (ex is FileNotFoundException or DirectoryNotFoundException)
        {
            return null;
        }
    }

    public void DeleteFile(Guid id)
    {
        try { File.Delete(PathOf(id)); }
        catch (DirectoryNotFoundException) { }
        // Mesajın teslimi dosya yüzünden başarısız sayılmasın; kalan dosyayı saatlik temizlik siler.
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            _logger.LogWarning(ex, "Fotoğraf dosyası silinemedi: {Id}", id);
        }
    }

    public async Task DropAsync(MimirDbContext db, Expression<Func<Photo, bool>> which, CancellationToken ct)
    {
        var ids = await db.Photos.Where(which).Select(p => p.Id).ToListAsync(ct);
        if (ids.Count == 0) return;
        await db.Photos.Where(p => ids.Contains(p.Id)).ExecuteDeleteAsync(ct);
        ids.ForEach(DeleteFile);
    }

    /// <summary> Verilen mesajlardan artık sunucuda olmayanların fotoğraflarını siler. </summary>
    public Task DropDeliveredAsync(MimirDbContext db, List<Guid> messageIds, CancellationToken ct) =>
        DropAsync(db, p => messageIds.Contains(p.MessageId) && !db.Messages.Any(m => m.Id == p.MessageId), ct);

    /// <summary> Mesajı hiç gelmeyen ya da süresi dolan fotoğraflar ile kaydı kalmayan dosyalar. </summary>
    public async Task SweepAsync(MimirDbContext db, CancellationToken ct)
    {
        var cutoff = DateTime.UtcNow - MessageGrace;
        await DropAsync(db, p => p.CreatedAt < cutoff && !db.Messages.Any(m => m.Id == p.MessageId), ct);

        if (!Directory.Exists(_directory)) return;
        var stale = new DirectoryInfo(_directory).EnumerateFiles()
            .Where(f => f.LastWriteTimeUtc < DateTime.UtcNow - FileGrace)
            .Select(f => (File: f, Known: Guid.TryParseExact(Path.GetFileNameWithoutExtension(f.Name), "N", out var id), Id: id))
            .Where(f => f.Known && (f.File.Extension is "" or Partial))
            .ToList();
        foreach (var batch in stale.Chunk(500))
        {
            var ids = batch.Select(f => f.Id).ToList();
            var kept = await db.Photos.Where(p => ids.Contains(p.Id)).Select(p => p.Id).ToListAsync(ct);
            foreach (var orphan in batch.Where(f => f.File.Extension == Partial || !kept.Contains(f.Id)))
                orphan.File.Delete();
        }
    }
}
