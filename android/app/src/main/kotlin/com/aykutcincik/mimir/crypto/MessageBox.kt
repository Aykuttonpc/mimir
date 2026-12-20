package com.aykutcincik.mimir.crypto

import android.content.Context
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.MessageDto
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Mesajların asıl yeri bu cihazdır. Sunucu mesajı yalnızca teslim edilene kadar tutar:
 * burada kaydedilen her mesaj için alındı bildirilir ve sunucudaki kopya silinir.
 */
object MessageBox {
    /** Sohbet listesi satırı için yerel özet. */
    class Summary(val last: MessageDto?, val unread: Int)

    private const val MAX_ROUNDS = 25

    // Aynı mesajı iki eşitleme birden işlemesin; Olm bir mesajı yalnızca bir kez çözer.
    private val mutex = Mutex()

    private val _foreground = MutableStateFlow(false)
    /** Uygulama ekranda mı? Arka plandayken gelen mesaj okunmuş sayılmaz. */
    val foreground: StateFlow<Boolean> = _foreground

    fun setForeground(value: Boolean) { _foreground.value = value }

    /**
     * Bekleyen mesajları indirir, çözer, kaydeder ve sunucuya alındı bildirir.
     * Yerel depo kullanılamıyorsa `false` döner; çağıran eski yola (sunucudan listeleme) düşer.
     */
    suspend fun sync(context: Context, accessToken: String, userId: String): Boolean = withContext(Dispatchers.IO) {
        E2ee.attach(context, accessToken, userId)
        val store = E2ee.storeOf(userId) ?: return@withContext false
        val api = Apis.messaging(accessToken)
        try {
            mutex.withLock {
                repeat(MAX_ROUNDS) {
                    val page = (api.pendingMessages() as? ApiResult.Success)?.value ?: return@withLock
                    if (page.isEmpty()) return@withLock
                    val done = ArrayList<Long>(page.size)
                    for (p in page) {
                        if (!save(store, p.toMessage(), p.unread && p.senderId != userId)) break
                        done += p.seq
                    }
                    // Alındı bildirilemezse mesaj sunucuda kalır ve sonraki eşitlemede yeniden gelir.
                    if (done.isEmpty() || api.ackMessages(done) !is ApiResult.Success) return@withLock
                    if (done.size < page.size) return@withLock
                }
            }
        } finally {
            api.close()
        }
        true
    }

    /** `false`: mesaj şimdilik çözülemedi; alındı bildirilmez, sonra yeniden denenir. */
    private suspend fun save(store: SecureStore, msg: MessageDto, unread: Boolean): Boolean {
        val existing = store.messages.get(msg.id, store)
        // Sunucu teslim ettiği mesajı saklamaz; düzenleme ve silmenin sahibi burada doğrulanır.
        if (existing != null && existing.senderId != msg.senderId) return true
        if (msg.deletedAt != null) {
            store.messages.delete(msg.id)
            return true
        }
        if (existing != null && existing.editedAt == msg.editedAt) return true
        val text = E2ee.open(msg.content, msg.senderId) ?: return false
        store.messages.put(
            msg.copy(content = text, createdAt = existing?.createdAt ?: msg.createdAt),
            unread = existing == null && unread,
            store = store,
        )
        return true
    }

    suspend fun page(userId: String, conversationId: String, limit: Int = 500): List<MessageDto>? =
        withStore(userId) { it.messages.page(conversationId, limit, it) }

    suspend fun summary(userId: String, conversationId: String): Summary? = withStore(userId) {
        Summary(it.messages.page(conversationId, 1, it).lastOrNull(), it.messages.unreadCount(conversationId))
    }

    suspend fun markRead(userId: String, conversationId: String) {
        withStore(userId) { it.messages.markRead(conversationId) }
    }

    /** Kendi düzenlememiz sunucudan geri gelmez; yerel kayıt burada güncellenir. */
    suspend fun editLocal(userId: String, messageId: String, plaintext: String, editedAt: String) {
        withStore(userId) { store ->
            val existing = store.messages.get(messageId, store) ?: return@withStore
            store.messages.put(existing.copy(content = plaintext, editedAt = editedAt), unread = false, store = store)
        }
    }

    suspend fun deleteLocal(userId: String, messageId: String) {
        withStore(userId) { it.messages.delete(messageId) }
    }

    /** Okunmamış ve henüz bildirimi gösterilmemiş mesajlar; dönenler gösterilmiş sayılır. */
    suspend fun takeUnnotified(userId: String): List<MessageDto> =
        withStore(userId) { it.messages.takeUnnotified(it) } ?: emptyList()

    private suspend fun <T> withStore(userId: String, block: (SecureStore) -> T): T? = withContext(Dispatchers.IO) {
        val store = E2ee.storeOf(userId) ?: return@withContext null
        mutex.withLock { block(store) }
    }
}
