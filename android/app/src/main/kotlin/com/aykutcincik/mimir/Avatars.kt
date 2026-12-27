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
import com.aykutcincik.mimir.crypto.E2ee
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.crypto.E2eeNetworkException
import com.aykutcincik.mimir.crypto.SecureStore
import com.aykutcincik.mimir.crypto.ffi.BodyKind
import com.aykutcincik.mimir.crypto.ffi.ItemKind
import com.aykutcincik.mimir.crypto.ffi.PhotoNote
import com.aykutcincik.mimir.crypto.ffi.bodyKind
import com.aykutcincik.mimir.crypto.ffi.openPhoto
import com.aykutcincik.mimir.crypto.ffi.photoBody
import com.aykutcincik.mimir.crypto.ffi.sealPhoto
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.AvatarDataDto
import com.aykutcincik.mimir.data.AvatarKeyDto
import com.aykutcincik.mimir.data.AvatarRef
import com.aykutcincik.mimir.data.FriendsApi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.UUID

/**
 * Uçtan uca şifreli profil fotoğrafları (ADR-032). Anahtar ve resim sürümüne göre cihazda,
 * [SecureStore] anahtarıyla şifreli saklanır; yalnızca değişen indirilir.
 */
object Avatars {
    class Photo(val jpeg: String, val image: ImageBitmap)

    private const val SIDE = 256
    private const val QUALITY = 85
    private const val MAX_SIDE = 512
    private const val MAX_BYTES = 96 * 1024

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

    /** Oturum hiç açılmadıysa da klasörü siler. */
    suspend fun erase(ctx: Context) = withContext(Dispatchers.IO) {
        busy.withLock {
            folder = File(ctx.applicationContext.filesDir, "avatars")
            wipe()
        }
    }

    private fun wipe() {
        api?.close()
        api = null
        owner = ""
        folder?.deleteRecursively()
        photos = emptyMap()
    }

    suspend fun refresh() = withContext(Dispatchers.IO) { busy.withLock { reload() } }

    private suspend fun reload() {
        val client = api ?: return
        val dir = folder ?: return
        val store = E2ee.storeOf(owner) ?: return
        val list = (client.avatars() as? ApiResult.Success)?.value ?: return
        dir.mkdirs()
        val next = mutableMapOf<String, Photo>()
        val keep = mutableSetOf<String>()
        for (ref in list) {
            val name = fileName(ref) ?: continue
            val keyFile = File(dir, "$name.key")
            val photoFile = File(dir, "$name.img")
            keep += listOf(keyFile.name, photoFile.name)
            val note = (read(store, keyFile) ?: receiveKey(client, store, ref, keyFile))?.let { noteOf(it, ref.version) }
            val jpeg = read(store, photoFile) ?: note?.let { download(client, ref, it) }?.also { write(store, photoFile, it) }
            val photo = jpeg?.let { text -> decode(text)?.let { Photo(text, it) } }
            // İnemeyen yeni sürümün yerine eldeki gösterilir.
            (photo ?: photos[ref.username])?.let { next[ref.username] = it }
        }
        dir.listFiles()?.filter { it.name !in keep }?.forEach { it.delete() }
        photos = next
        list.find { it.userId == owner }?.let { mine -> share(client, store, dir, mine) }
    }

    // Ad sunucudan gelir; dosya yoluna yalnızca kimlik biçimindeyse girer.
    private fun fileName(ref: AvatarRef): String? =
        runCatching { "${UUID.fromString(ref.userId)}_${UUID.fromString(ref.version)}" }.getOrNull()

    private fun read(store: SecureStore, file: File): String? =
        runCatching { if (file.exists()) store.openText(file.readBytes()) else null }.getOrNull()

    private fun write(store: SecureStore, file: File, text: String) = file.writeBytes(store.sealText(text))

    private suspend fun receiveKey(client: FriendsApi, store: SecureStore, ref: AvatarRef, file: File): String? {
        val content = ref.key ?: return null
        var note: String? = null
        try {
            // Anahtar bir kez açılır; şifreleme durumu ilerlemeden dosyaya yazılır.
            E2ee.receive(ref.userId, E2ee.AVATAR_CONTEXT, ref.version, content) { item ->
                note = item?.takeIf { it.kind == ItemKind.AVATAR && noteOf(it.body, ref.version) != null }?.body
                note?.let { write(store, file, it) }
            }
        } catch (e: E2eeException) {
            // Cihaz onay bekliyor ya da bağlantı yok: anahtar sunucuda bekler.
            return null
        }
        if (note == null) client.dropAvatarKey(ref.userId)
        return note
    }

    private fun noteOf(body: String, version: String): PhotoNote? =
        (bodyKind(body) as? BodyKind.Photo)?.note?.takeIf { it.id == version && fits(it) }

    private fun fits(note: PhotoNote) =
        note.width.toInt() in 1..MAX_SIDE && note.height.toInt() in 1..MAX_SIDE && note.size.toInt() in 1..MAX_BYTES

    private suspend fun download(client: FriendsApi, ref: AvatarRef, note: PhotoNote): String? {
        val sealed = (client.avatar(ref.userId) as? ApiResult.Success)?.value?.takeIf { it.version == ref.version } ?: return null
        return runCatching {
            Base64.encodeToString(openPhoto(note, Base64.decode(sealed.data, Base64.DEFAULT)), Base64.NO_WRAP)
        }.getOrNull()
    }

    /** Anahtarı henüz almamış arkadaş cihazlarına ve kendi öbür cihazlarımıza gönderir. */
    private suspend fun share(client: FriendsApi, store: SecureStore, dir: File, mine: AvatarRef) {
        val note = fileName(mine)?.let { read(store, File(dir, "$it.key")) } ?: return
        val missing = (client.missingAvatarKeys() as? ApiResult.Success)?.value ?: return
        if (missing.version != mine.version) return
        for ((userId, devices) in missing.devices.groupBy { it.userId }) {
            val sealed = try {
                E2ee.sealAvatar(userId, devices.map { it.curve25519 }, mine.version, note)
            } catch (e: E2eeNetworkException) {
                // Kalanlar sonraki tazelemede gider.
                return
            } catch (e: E2eeException) {
                continue
            }
            val keys = devices.mapNotNull { d -> sealed[d.curve25519]?.let { AvatarKeyDto(d.deviceId, it) } }
            if (keys.isNotEmpty() && client.shareAvatar(mine.version, keys) !is ApiResult.Success) return
        }
    }

    private fun decode(jpeg: String): ImageBitmap? = runCatching {
        val bytes = Base64.decode(jpeg, Base64.DEFAULT)
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
    }.getOrNull()

    /** @return kullanıcıya gösterilecek hata, yoksa null */
    suspend fun set(ctx: Context, uri: Uri): String? = withContext(Dispatchers.IO) {
        val jpeg = runCatching { shrink(ctx, uri) }.getOrNull() ?: return@withContext "Bu resim açılamadı"
        val sealed = runCatching { sealPhoto(jpeg) }.getOrNull() ?: return@withContext "Bu resim açılamadı"
        val note = sealed.note.copy(id = UUID.randomUUID().toString())
        if (!fits(note)) return@withContext "Bu resim açılamadı"
        val result = busy.withLock {
            val client = api ?: return@withLock null
            val dir = folder ?: return@withLock null
            val store = E2ee.storeOf(owner) ?: return@withContext "Şifreleme hazır değil, biraz sonra yeniden dene"
            // Anahtar yüklemeden önce saklanır; yoksa yanıt kaybolursa fotoğrafı kimse açamaz.
            dir.mkdirs()
            write(store, File(dir, "${owner.lowercase()}_${note.id}.key"), photoBody(note))
            client.setAvatar(AvatarDataDto(note.id, Base64.encodeToString(sealed.data, Base64.NO_WRAP)))
        }
        finish(result)
    }

    suspend fun remove(): String? = withContext(Dispatchers.IO) { finish(busy.withLock { api }?.removeAvatar()) }

    private suspend fun finish(result: ApiResult<Unit>?): String? = when (result) {
        is ApiResult.Success -> { refresh(); null }
        is ApiResult.Error -> if (result.code == 429) "Çok hızlı gidiyorsun, biraz bekle" else "Fotoğraf kaydedilemedi (${result.code})"
        else -> "Sunucuya ulaşılamadı"
    }

    // Yeniden kodlanınca konum gibi gizli bilgiler de resimden düşer.
    private fun shrink(ctx: Context, uri: Uri): ByteArray? {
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
        return out.toByteArray()
    }
}
