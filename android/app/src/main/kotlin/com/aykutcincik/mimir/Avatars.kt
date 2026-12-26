package com.aykutcincik.mimir

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.util.Base64
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.FriendsApi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File

/** Profil fotoğrafları (ADR-032). Resimler sürümüne göre cihazda saklanır, yalnızca değişen indirilir. */
object Avatars {
    class Photo(val jpeg: String, val image: ImageBitmap)

    private const val SIDE = 256
    private const val QUALITY = 85

    /** Kullanıcı adından fotoğrafa. */
    var photos by mutableStateOf<Map<String, Photo>>(emptyMap())
        private set

    private val busy = Mutex()
    private var api: FriendsApi? = null
    private var owner = ""
    private var folder: File? = null

    suspend fun bind(ctx: Context, accessToken: String, userId: String) = withContext(Dispatchers.IO) {
        busy.withLock {
            if (owner.isNotEmpty() && owner != userId) wipe()
            owner = userId
            folder = File(ctx.applicationContext.filesDir, "avatars")
            api?.close()
            api = Apis.friends(accessToken)
        }
    }

    suspend fun signOut() = withContext(Dispatchers.IO) { busy.withLock { wipe() } }

    private fun wipe() {
        api?.close()
        api = null
        owner = ""
        folder?.deleteRecursively()
        photos = emptyMap()
    }

    suspend fun refresh() = withContext(Dispatchers.IO) {
        busy.withLock {
            val client = api ?: return@withLock
            val dir = folder ?: return@withLock
            val list = (client.avatars() as? ApiResult.Success)?.value ?: return@withLock
            dir.mkdirs()
            val next = mutableMapOf<String, Photo>()
            val keep = mutableSetOf<String>()
            for (ref in list) {
                val file = File(dir, "${ref.userId}_${ref.version}")
                val known = runCatching { file.readText() }.getOrNull()
                val jpeg = known ?: (client.avatar(ref.userId) as? ApiResult.Success)?.value?.jpeg
                val image = jpeg?.let(::decode)
                if (image == null) {
                    // İnemeyen yeni sürümün yerine eldeki gösterilir.
                    photos[ref.username]?.let { next[ref.username] = it }
                    continue
                }
                if (known == null) runCatching { file.writeText(jpeg) }
                keep += file.name
                next[ref.username] = Photo(jpeg, image)
            }
            dir.listFiles()?.filter { it.name !in keep }?.forEach { it.delete() }
            photos = next
        }
    }

    private fun decode(jpeg: String): ImageBitmap? = runCatching {
        val bytes = Base64.decode(jpeg, Base64.DEFAULT)
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
    }.getOrNull()

    /** @return kullanıcıya gösterilecek hata, yoksa null */
    suspend fun set(ctx: Context, uri: Uri): String? = withContext(Dispatchers.IO) {
        val jpeg = runCatching { shrink(ctx, uri) }.getOrNull() ?: return@withContext "Bu resim açılamadı"
        finish(busy.withLock { api }?.setAvatar(jpeg))
    }

    suspend fun remove(): String? = withContext(Dispatchers.IO) { finish(busy.withLock { api }?.removeAvatar()) }

    private suspend fun finish(result: ApiResult<Unit>?): String? = when (result) {
        is ApiResult.Success -> { refresh(); null }
        is ApiResult.Error -> if (result.code == 429) "Çok hızlı gidiyorsun, biraz bekle" else "Fotoğraf kaydedilemedi (${result.code})"
        else -> "Sunucuya ulaşılamadı"
    }

    // Yeniden kodlanınca konum gibi gizli bilgiler de resimden düşer.
    private fun shrink(ctx: Context, uri: Uri): String? {
        val source = ctx.contentResolver
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        source.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, size) }
        val shortest = minOf(size.outWidth, size.outHeight)
        if (shortest <= 0) return null
        val options = BitmapFactory.Options().apply {
            inSampleSize = 1
            while (shortest / (inSampleSize * 2) >= SIDE) inSampleSize *= 2
        }
        val raw = source.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) } ?: return null
        val turn = source.openInputStream(uri)?.use {
            runCatching { ExifInterface(it).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL) }.getOrNull()
        }
        val side = minOf(raw.width, raw.height)
        val matrix = Matrix().apply {
            postScale(SIDE.toFloat() / side, SIDE.toFloat() / side)
            when (turn) {
                ExifInterface.ORIENTATION_ROTATE_90 -> postRotate(90f)
                ExifInterface.ORIENTATION_ROTATE_180 -> postRotate(180f)
                ExifInterface.ORIENTATION_ROTATE_270 -> postRotate(270f)
            }
        }
        val square = Bitmap.createBitmap(raw, (raw.width - side) / 2, (raw.height - side) / 2, side, side, matrix, true)
        // Saydam yerler JPEG'de siyah çıkmasın.
        val flat = Bitmap.createBitmap(SIDE, SIDE, Bitmap.Config.ARGB_8888)
        android.graphics.Canvas(flat).apply {
            drawColor(android.graphics.Color.WHITE)
            drawBitmap(square, null, android.graphics.Rect(0, 0, SIDE, SIDE), null)
        }
        val out = ByteArrayOutputStream()
        flat.compress(Bitmap.CompressFormat.JPEG, QUALITY, out)
        return Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP)
    }
}
