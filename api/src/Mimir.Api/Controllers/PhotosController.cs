using System.Security.Claims;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;
using Microsoft.AspNetCore.RateLimiting;
using Microsoft.EntityFrameworkCore;
using Mimir.Api.Data;
using Mimir.Api.Domain;
using Mimir.Api.Services.Conversations;
using Mimir.Api.Services.Photos;

namespace Mimir.Api.Controllers;

/// <summary> Şifreli fotoğraf baytlarını teslim edilene kadar taşır (ADR-031). </summary>
[ApiController]
[Route("api/photos")]
[Authorize]
public class PhotosController(
    MimirDbContext db, IConversationService conversations, PhotoStore photos, ILogger<PhotosController> logger) : ControllerBase
{
    private Guid CurrentUserId =>
        Guid.TryParse(User.FindFirstValue(ClaimTypes.NameIdentifier) ?? User.FindFirstValue("sub"), out var id)
            ? id
            : throw new InvalidOperationException("user_id_missing");

    // POST /api/photos/{conversationId}/{messageId} — gövde ham bayttır; mesaj bundan sonra, aynı kimlikle gönderilir
    [HttpPost("{conversationId:guid}/{messageId:guid}")]
    [EnableRateLimiting("photo-upload")]
    [RequestSizeLimit(PhotoStore.MaxBytes)]
    public async Task<IActionResult> Upload(Guid conversationId, Guid messageId, CancellationToken ct)
    {
        var me = CurrentUserId;
        if (Request.ContentLength is not { } length) return StatusCode(411, new { error = "length_required" });
        if (length > PhotoStore.MaxBytes) return StatusCode(413, new { error = "photo_too_large" });
        if (length == 0) return BadRequest(new { error = "photo_empty" });
        if (await conversations.GetActiveMemberAsync(conversationId, me, ct) is null) return NotFound();
        if (await db.Messages.AnyAsync(m => m.Id == messageId, ct)) return Conflict(new { error = "already_sent" });

        // Yarıda kalıp yeniden denenen yükleme öncekinin yerine geçer; kotayı iki kez doldurmaz.
        await photos.DropAsync(db, p => p.UploaderId == me && p.MessageId == messageId, ct);
        var waiting = await db.Photos.Where(p => p.UploaderId == me).SumAsync(p => (long)p.Size, ct);
        if (waiting + length > PhotoStore.MaxWaitingBytes) return StatusCode(429, new { error = "photo_quota" });

        var photo = new Photo
        {
            Id = Guid.NewGuid(), ConversationId = conversationId, UploaderId = me, MessageId = messageId, Size = (int)length,
        };
        try
        {
            if (!photos.HasRoom())
            {
                logger.LogError("Fotoğraf reddedildi: diskte yer az");
                return StatusCode(507, new { error = "storage_full" });
            }
            if (!await photos.WriteAsync(photo.Id, Request.Body, photo.Size, ct))
                return BadRequest(new { error = "photo_incomplete" });
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException && ex is not BadHttpRequestException)
        {
            if (ct.IsCancellationRequested) throw;
            logger.LogError(ex, "Fotoğraf diske yazılamadı");
            return StatusCode(507, new { error = "storage_full" });
        }

        db.Photos.Add(photo);
        try
        {
            await db.SaveChangesAsync(ct);
        }
        catch (Exception ex)
        {
            photos.DeleteFile(photo.Id);
            // Aynı mesaj için eş zamanlı ikinci yükleme ya da bu sırada silinen sohbet.
            if (ex is DbUpdateException) return Conflict(new { error = "photo_conflict" });
            throw;
        }
        return Ok(new { id = photo.Id });
    }

    // GET /api/photos/{id} — üye olmayan, dosyanın var olduğunu da öğrenmez
    [HttpGet("{id:guid}")]
    [EnableRateLimiting("photo-download")]
    public async Task<IActionResult> Download(Guid id, CancellationToken ct)
    {
        var photo = await db.Photos.AsNoTracking().FirstOrDefaultAsync(p => p.Id == id, ct);
        if (photo is null || await conversations.GetActiveMemberAsync(photo.ConversationId, CurrentUserId, ct) is null)
            return NotFound();
        if (photos.Open(id) is not { } file) return NotFound();
        Response.Headers.CacheControl = "no-store";
        Response.Headers.XContentTypeOptions = "nosniff";
        return File(file, "application/octet-stream");
    }
}
