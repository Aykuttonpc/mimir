package com.aykutcincik.mimir.crypto

import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.crypto.ffi.BodyKind
import com.aykutcincik.mimir.crypto.ffi.CryptoException
import com.aykutcincik.mimir.crypto.ffi.Item
import com.aykutcincik.mimir.crypto.ffi.ItemKind
import com.aykutcincik.mimir.crypto.ffi.PhotoNote
import com.aykutcincik.mimir.crypto.ffi.bodyKind
import com.aykutcincik.mimir.crypto.ffi.openPhoto
import com.aykutcincik.mimir.crypto.ffi.photoBody
import com.aykutcincik.mimir.crypto.ffi.sealPhoto
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.MessageDto
import com.aykutcincik.mimir.data.MessagingApi
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.time.Instant
import java.util.concurrent.ConcurrentHashMap

/** Mesaj bir fotoğraf taşıyorsa onun tanımı. */
fun photoNote(content: String): PhotoNote? = (bodyKind(content) as? BodyKind.Photo)?.note

/** Bu cihazdaki fotoğraflar; mesajlarla aynı anahtarla şifreli dosyalardır. Boş dosya "artık yok" demektir. */
internal class PhotoFiles(private val dir: File, private val store: SecureStore) {
    sealed interface Saved {
        class Here(val jpeg: ByteArray) : Saved
        data object Gone : Saved
        data object Unknown : Saved
    }

    fun get(messageId: String): Saved {
        val file = file(messageId) ?: return Saved.Gone
        if (!file.exists()) return Saved.Unknown
        val sealed = runCatching { file.readBytes() }.getOrNull() ?: return Saved.Unknown
        if (sealed.isEmpty()) return Saved.Gone
        return store.openBytes(sealed)?.let { Saved.Here(it) } ?: Saved.Unknown
    }

    fun put(messageId: String, jpeg: ByteArray?) {
        val target = file(messageId) ?: return
        dir.mkdirs()
        val tmp = File(dir, "${target.name}.tmp")
        FileOutputStream(tmp).use { it.write(jpeg?.let(store::sealBytes) ?: ByteArray(0)); it.fd.sync() }
        if (!tmp.renameTo(target)) throw IOException("fotoğraf yazılamadı")
    }

    fun delete(messageId: String) {
        file(messageId)?.delete()
    }

    // Kimliği sunucu verir; dosya yolu olarak kullanılmadan önce biçimi denetlenir.
    private fun file(messageId: String): File? = if (ID.matches(messageId)) File(dir, messageId.lowercase()) else null

    private companion object {
        val ID = Regex("[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}")
    }
}

/** Gönderilmeyi bekleyen fotoğraf; yeniden denemede aynı kimlik kullanılır, iki kez iletilmez. */
class PhotoDraft(val id: String, val jpeg: ByteArray) {
    internal var body: String? = null
}

/** Fotoğraf gönderme ve alma (ADR-031). */
object PhotoBox {
    /** Şifreli fotoğrafın sunucudaki üst sınırı. */
    private const val MAX_SEALED = 2 * 1024 * 1024 + 40

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    // İndirme uzun sürebilir; mesaj kilidi bu sırada tutulmaz.
    private val turn = Mutex()

    // Fotoğrafı inmeden alındısı verilmeyen satırlar: sunucu dosyayı alındıyla siler.
    private val waiting = ConcurrentHashMap<Long, String>()

    internal fun startRound() = waiting.clear()

    /** `true`: mesajın fotoğrafı henüz inmedi, alındısı verilmemeli. */
    internal fun mustWait(store: SecureStore, messageId: String, seq: Long): Boolean {
        val message = store.messages.get(messageId, store)?.message ?: return false
        if (photoNote(message.content) == null || store.photos.get(messageId) != PhotoFiles.Saved.Unknown) return false
        waiting[seq] = messageId
        return true
    }

    /** Bekleyen fotoğrafları arkada indirir; ağ hatasında kalanlar sonraki eşitlemede yeniden denenir. */
    internal fun fetchWaiting(accessToken: String, userId: String) {
        if (waiting.isEmpty()) return
        scope.launch {
            for (id in waiting.values.toSet()) {
                try {
                    photo(accessToken, userId, id)
                } catch (_: E2eeNetworkException) {
                    return@launch
                } catch (_: Exception) {
                    // Tek bozuk kayıt ötekilerin inmesini durdurmasın.
                }
            }
        }
    }

    /** Çözülmüş JPEG; artık yoksa `null`. Bu cihazda yoksa indirilir, saklanır ve alındısı verilir. */
    suspend fun photo(accessToken: String, userId: String, messageId: String): ByteArray? = withContext(Dispatchers.IO) {
        val store = MessageBox.readyStore(userId)
        if (messageId !in waiting.values) {
            (store.photos.get(messageId) as? PhotoFiles.Saved.Here)?.let { return@withContext it.jpeg }
        }
        turn.withLock {
            val api = Apis.messaging(accessToken)
            try {
                load(store, api, userId, messageId).also { acknowledge(api, messageId) }
            } catch (e: IOException) {
                throw E2eeException("Fotoğraf cihaza kaydedilemedi.")
            } finally {
                api.close()
            }
        }
    }

    private suspend fun load(store: SecureStore, api: MessagingApi, userId: String, messageId: String): ByteArray? {
        val message = MessageBox.withStore(userId) { it.messages.get(messageId, it)?.message } ?: return null
        val note = photoNote(message.content) ?: return null
        when (val saved = store.photos.get(messageId)) {
            is PhotoFiles.Saved.Here -> return saved.jpeg
            PhotoFiles.Saved.Gone -> return null
            PhotoFiles.Saved.Unknown -> Unit
        }
        val sealed = when (val r = api.downloadPhoto(note.id, MAX_SEALED)) {
            is ApiResult.Success -> r.value
            is ApiResult.Error -> when (r.code) {
                404 -> null
                429 -> throw E2eeNetworkException()
                else -> throw E2eeException("Fotoğraf inmedi (HTTP ${r.code}).")
            }
            is ApiResult.Failure -> throw E2eeNetworkException()
        }
        val jpeg = sealed?.let {
            try {
                openPhoto(note, it)
            } catch (_: CryptoException) {
                null
            }
        }
        // İndirme sürerken silinen mesajın fotoğrafı cihaza yazılmaz.
        MessageBox.withStore(userId) { if (it.messages.get(messageId, it) != null) it.photos.put(messageId, jpeg) }
        return jpeg
    }

    // Alındı ulaşmazsa mesaj yeniden gelir; fotoğraf cihazda olduğundan o zaman onaylanır.
    private suspend fun acknowledge(api: MessagingApi, messageId: String) {
        val done = waiting.filterValues { it == messageId }.keys.toList()
        if (done.isNotEmpty() && api.ackMessages(done) is ApiResult.Success) done.forEach { waiting.remove(it) }
    }

    // Ekran kapanınca yarıda kesilirse gitmiş mesaj bu cihaza yazılmamış olurdu.
    suspend fun send(
        accessToken: String, userId: String, conversationId: String, peerUserId: String?, isGroup: Boolean, draft: PhotoDraft,
    ) = withContext(NonCancellable + Dispatchers.IO) {
        MessageBox.readyStore(userId)
        val now = System.currentTimeMillis()
        val api = Apis.messaging(accessToken)
        try {
            val body = upload(api, conversationId, draft)
            val item = Item(ItemKind.MESSAGE, conversationId, draft.id, body, now)
            val sent = when (val r = MessageBox.post(item, peerUserId, isGroup) { api.sendMessage(conversationId, draft.id, it) }) {
                is ApiResult.Success -> r.value
                // Önceki deneme ulaşmış ama yanıtı kaybolmuş.
                is ApiResult.Error -> if (r.code == 409) {
                    MessageDto(draft.id, conversationId, userId, body, Instant.ofEpochMilli(now).toString())
                } else throw E2eeException("Sunucu kabul etmedi (HTTP ${r.code}).")
                is ApiResult.Failure -> throw E2eeException("Bağlantı hatası. Fotoğraf gönderilmedi.")
            }
            MessageBox.withStore(userId) {
                it.photos.put(draft.id, draft.jpeg)
                it.messages.insert(StoredMessage(sent.copy(content = body, editedAt = null), false, now), it)
            }
        } catch (e: IOException) {
            throw E2eeException("Fotoğraf cihaza kaydedilemedi.")
        } finally {
            api.close()
        }
    }

    /** Her deneme yeni anahtarla şifreler; sunucu yarım kalan öncekinin yerine bunu koyar. */
    private suspend fun upload(api: MessagingApi, conversationId: String, draft: PhotoDraft): String {
        try {
            val sealed = sealPhoto(draft.jpeg)
            return when (val r = api.uploadPhoto(conversationId, draft.id, sealed.data)) {
                is ApiResult.Success -> photoBody(sealed.note.copy(id = r.value)).also { draft.body = it }
                is ApiResult.Error -> draft.body?.takeIf { r.errorKey == "already_sent" } ?: throw E2eeException(reason(r))
                is ApiResult.Failure -> throw E2eeException("Bağlantı hatası. Fotoğraf gönderilmedi.")
            }
        } catch (_: CryptoException) {
            throw E2eeException("Bu fotoğraf açılamadı ya da desteklenmiyor.")
        }
    }

    private fun reason(r: ApiResult.Error): String = when {
        r.errorKey == "photo_quota" -> "Karşı tarafa ulaşmayı bekleyen çok fotoğrafın var. Biraz sonra yeniden dene."
        r.code == 429 -> "Çok hızlı fotoğraf gönderiyorsun. Bir dakika sonra yeniden dene."
        r.code == 413 -> "Fotoğraf çok büyük."
        r.code == 507 -> "Sunucuda fotoğraf için yer kalmadı."
        else -> "Sunucu fotoğrafı kabul etmedi (HTTP ${r.code})."
    }
}
