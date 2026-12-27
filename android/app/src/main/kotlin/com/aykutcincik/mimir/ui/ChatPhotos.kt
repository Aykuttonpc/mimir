package com.aykutcincik.mimir.ui

import android.content.ContentResolver
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color as Pixel
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.graphics.Paint
import android.media.ExifInterface
import android.net.Uri
import android.os.Build
import android.util.LruCache
import androidx.annotation.RequiresApi
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.crypto.PhotoBox
import com.aykutcincik.mimir.crypto.PhotoDraft
import com.aykutcincik.mimir.crypto.ffi.PhotoNote
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.util.UUID
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** Fotoğrafı küçültüp yeniden kodlar; konum ve öteki bilgiler yeni dosyaya geçmez. */
internal object PhotoCoder {
    const val MAX_SIDE = 2048
    private const val MAX_BYTES = 2 * 1024 * 1024
    private const val MAX_PIXELS = 120_000_000L

    fun shrink(resolver: ContentResolver, uri: Uri): ByteArray? = try {
        val picture = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) decodeNew(resolver, uri) else decodeOld(resolver, uri)
        picture?.let(::encode)
    } catch (_: Exception) {
        null
    } catch (_: OutOfMemoryError) {
        null
    }

    /** Yön bilgisini kendisi uygular; HEIC'te elle uygulamak iki kez döndürürdü. */
    @RequiresApi(Build.VERSION_CODES.P)
    private fun decodeNew(resolver: ContentResolver, uri: Uri): Bitmap =
        ImageDecoder.decodeBitmap(ImageDecoder.createSource(resolver, uri)) { decoder, info, _ ->
            val (w, h) = info.size.width to info.size.height
            require(w.toLong() * h <= MAX_PIXELS)
            val scale = min(1f, MAX_SIDE.toFloat() / max(w, h))
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            decoder.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
            decoder.setTargetSize(max(1, (w * scale).roundToInt()), max(1, (h * scale).roundToInt()))
        }

    private fun decodeOld(resolver: ContentResolver, uri: Uri): Bitmap? {
        val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) }
        val (w, h) = options.outWidth to options.outHeight
        if (w <= 0 || h <= 0 || w.toLong() * h > MAX_PIXELS) return null
        val turn = resolver.openInputStream(uri)?.use { stream ->
            runCatching {
                ExifInterface(stream).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
            }.getOrDefault(ExifInterface.ORIENTATION_NORMAL)
        }
        options.inJustDecodeBounds = false
        options.inSampleSize = sample(max(w, h), MAX_SIDE)
        val raw = resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) } ?: return null
        val scale = min(1f, MAX_SIDE.toFloat() / max(raw.width, raw.height))
        val matrix = Matrix().apply {
            postScale(scale, scale)
            when (turn) {
                ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> postScale(-1f, 1f)
                ExifInterface.ORIENTATION_ROTATE_180 -> postRotate(180f)
                ExifInterface.ORIENTATION_FLIP_VERTICAL -> postScale(1f, -1f)
                ExifInterface.ORIENTATION_TRANSPOSE -> { postRotate(90f); postScale(-1f, 1f) }
                ExifInterface.ORIENTATION_ROTATE_90 -> postRotate(90f)
                ExifInterface.ORIENTATION_TRANSVERSE -> { postRotate(270f); postScale(-1f, 1f) }
                ExifInterface.ORIENTATION_ROTATE_270 -> postRotate(270f)
            }
        }
        return Bitmap.createBitmap(raw, 0, 0, raw.width, raw.height, matrix, true)
    }

    private fun encode(picture: Bitmap): ByteArray? {
        var side = MAX_SIDE
        while (side >= 512) {
            val scale = min(1f, side.toFloat() / max(picture.width, picture.height))
            val flat = Bitmap.createBitmap(
                max(1, (picture.width * scale).roundToInt()), max(1, (picture.height * scale).roundToInt()),
                Bitmap.Config.ARGB_8888,
            )
            Canvas(flat).apply {
                drawColor(Pixel.WHITE)
                scale(flat.width / picture.width.toFloat(), flat.height / picture.height.toFloat())
                drawBitmap(picture, 0f, 0f, Paint(Paint.FILTER_BITMAP_FLAG))
            }
            for (quality in intArrayOf(85, 72, 58)) {
                val out = ByteArrayOutputStream()
                if (flat.compress(Bitmap.CompressFormat.JPEG, quality, out) && out.size() <= MAX_BYTES) return out.toByteArray()
            }
            side /= 2
        }
        return null
    }

    fun decode(jpeg: ByteArray, side: Int): Bitmap? = try {
        val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size, options)
        val longest = max(options.outWidth, options.outHeight)
        if (longest !in 1..MAX_SIDE) null
        else BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size, BitmapFactory.Options().apply { inSampleSize = sample(longest, side) })
    } catch (_: OutOfMemoryError) {
        null
    }

    private fun sample(longest: Int, side: Int): Int {
        var n = 1
        while (longest / (n * 2) >= side) n *= 2
        return n
    }
}

private val previews = object : LruCache<String, Bitmap>(24 * 1024 * 1024) {
    override fun sizeOf(key: String, value: Bitmap) = value.byteCount
}

private suspend fun loadPhoto(accessToken: String, userId: String, messageId: String, side: Int): Bitmap? =
    PhotoBox.photo(accessToken, userId, messageId)?.let { withContext(Dispatchers.Default) { PhotoCoder.decode(it, side) } }

@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun PhotoBubble(
    accessToken: String, userId: String, messageId: String, note: PhotoNote, isMine: Boolean, onLongPress: () -> Unit,
) {
    var image by remember(messageId) { mutableStateOf(previews.get(messageId)) }
    var problem by remember(messageId) { mutableStateOf<String?>(null) }
    var gone by remember(messageId) { mutableStateOf(false) }
    var attempt by remember(messageId) { mutableIntStateOf(0) }
    var opened by remember(messageId) { mutableStateOf(false) }

    LaunchedEffect(messageId, attempt) {
        if (image != null) return@LaunchedEffect
        try {
            val loaded = loadPhoto(accessToken, userId, messageId, 640)
            if (loaded == null) {
                gone = true
                problem = "Fotoğraf artık açılamıyor."
            } else {
                previews.put(messageId, loaded)
                image = loaded
            }
        } catch (_: E2eeException) {
            problem = "Fotoğraf inmedi. Yeniden dene"
        }
    }

    val width = max(note.width.toInt(), 1).toFloat()
    val height = max(note.height.toInt(), 1).toFloat()
    val scale = minOf(1f, 240f / width, 300f / height)
    val name = if (isMine) "Gönderdiğin fotoğraf" else "Gelen fotoğraf"
    val label = problem?.let { "$name. $it" } ?: if (image == null) "$name, yükleniyor" else name
    Box(
        modifier = Modifier
            .size(max(72f, width * scale).dp, max(48f, height * scale).dp)
            .clip(RoundedCornerShape(10.dp))
            .background(MaterialTheme.colorScheme.surfaceVariant)
            .combinedClickable(
                onClickLabel = if (image != null) "Tam ekran aç" else null,
                onLongClickLabel = if (isMine) "Seçenekler" else null,
                onLongClick = onLongPress,
                onClick = {
                    if (image != null) opened = true
                    else if (problem != null && !gone) { problem = null; attempt++ }
                },
            )
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        val shown = image
        val text = problem
        when {
            shown != null -> Image(
                shown.asImageBitmap(), contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize(),
            )
            text != null -> Text(
                text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center, modifier = Modifier.padding(8.dp),
            )
            else -> CircularProgressIndicator(modifier = Modifier.size(24.dp))
        }
    }
    if (opened) PhotoViewer(accessToken, userId, messageId, image) { opened = false }
}

@Composable
private fun PhotoViewer(accessToken: String, userId: String, messageId: String, preview: Bitmap?, onClose: () -> Unit) {
    var image by remember { mutableStateOf(preview) }
    LaunchedEffect(messageId) {
        try {
            loadPhoto(accessToken, userId, messageId, PhotoCoder.MAX_SIDE)?.let { image = it }
        } catch (_: E2eeException) {
            // Küçük hali ekranda kalır.
        }
    }
    Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Box(Modifier.fillMaxSize().background(Color.Black)) {
            image?.let {
                Image(
                    it.asImageBitmap(), contentDescription = "Fotoğraf", contentScale = ContentScale.Fit,
                    modifier = Modifier.fillMaxSize().safeDrawingPadding(),
                )
            }
            IconButton(
                onClick = onClose,
                colors = IconButtonDefaults.iconButtonColors(
                    containerColor = Color.Black.copy(alpha = 0.6f), contentColor = Color.White,
                ),
                modifier = Modifier.align(Alignment.TopEnd).safeDrawingPadding().padding(8.dp).size(48.dp),
            ) { Icon(Icons.Filled.Close, contentDescription = "Kapat") }
        }
    }
}

/** Seçilen fotoğrafı küçültür, önizletir ve gönderir. [send] başarısızsa [E2eeException] atar. */
@Composable
internal fun PhotoDraftDialog(uri: Uri, title: String, send: suspend (PhotoDraft) -> Unit, onClose: () -> Unit) {
    val resolver = LocalContext.current.contentResolver
    val scope = rememberCoroutineScope()
    var draft by remember(uri) { mutableStateOf<PhotoDraft?>(null) }
    var image by remember(uri) { mutableStateOf<Bitmap?>(null) }
    var problem by remember(uri) { mutableStateOf<String?>(null) }
    var sending by remember(uri) { mutableStateOf(false) }

    LaunchedEffect(uri) {
        val jpeg = withContext(Dispatchers.IO) { PhotoCoder.shrink(resolver, uri) }
        val shown = jpeg?.let { withContext(Dispatchers.Default) { PhotoCoder.decode(it, 1024) } }
        if (jpeg == null || shown == null) {
            problem = "Bu fotoğraf açılamadı."
        } else {
            image = shown
            draft = PhotoDraft(UUID.randomUUID().toString(), jpeg)
        }
    }

    AlertDialog(
        // Gönderilirken kapanırsa mesaj gitmiş ama bu cihaza kaydedilmemiş olabilir.
        onDismissRequest = { if (!sending) onClose() },
        title = { Text("Fotoğraf gönder") },
        text = {
            Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                val shown = image
                if (shown != null) {
                    Image(
                        shown.asImageBitmap(), contentDescription = "Göndereceğin fotoğraf", contentScale = ContentScale.Fit,
                        modifier = Modifier.heightIn(max = 320.dp).clip(RoundedCornerShape(14.dp)),
                    )
                    Text(title, style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(top = 8.dp))
                } else if (problem == null) {
                    CircularProgressIndicator()
                    Text("Fotoğraf hazırlanıyor…", modifier = Modifier.padding(top = 8.dp))
                }
                problem?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(top = 8.dp)) }
            }
        },
        confirmButton = {
            TextButton(
                enabled = draft != null && !sending,
                onClick = {
                    val ready = draft ?: return@TextButton
                    sending = true
                    problem = null
                    scope.launch {
                        try {
                            send(ready)
                            onClose()
                        } catch (e: E2eeException) {
                            problem = e.message
                        }
                        sending = false
                    }
                },
            ) { Text(if (sending) "Gönderiliyor…" else if (draft != null && problem != null) "Yeniden dene" else "Gönder") }
        },
        dismissButton = { TextButton(enabled = !sending, onClick = onClose) { Text("Vazgeç") } },
    )
}
