package com.aykutcincik.mimir.crypto

import android.content.Context
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.crypto.ffi.FlowException
import com.aykutcincik.mimir.crypto.ffi.GroupEngine
import com.aykutcincik.mimir.crypto.ffi.GroupPost
import com.aykutcincik.mimir.crypto.ffi.Item
import com.aykutcincik.mimir.crypto.ffi.ItemKind
import com.aykutcincik.mimir.crypto.ffi.OpenedItem
import com.aykutcincik.mimir.crypto.ffi.isGroupEnvelope
import com.aykutcincik.mimir.crypto.ffi.isSealed
import com.aykutcincik.mimir.crypto.ffi.textBody
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.MessageDto
import com.aykutcincik.mimir.data.MessagingApi
import com.aykutcincik.mimir.data.PendingMessageDto
import com.aykutcincik.mimir.data.SendPolicy
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.time.Instant

/**
 * Mesajların asıl yeri bu cihazdır. Sunucu mesajı yalnızca teslim edilene kadar tutar:
 * burada kaydedilen her mesaj için alındı bildirilir ve sunucudaki kopya silinir.
 */
object MessageBox {
    /** Sohbet listesi satırı için yerel özet. */
    class Summary(val last: MessageDto?, val unread: Int)

    private const val PAGE = 200
    private val RETRIED = setOf("stale_epoch", "rekey_required", "not_in_group")

    // Kilit sırası: önce bu, sonra E2ee. E2ee buraya yalnızca kendi kilidini bıraktıktan sonra ya da
    // ikisi de tutulurken (Held) döner.
    private val mutex = Mutex()

    // Açık metin yalnızca grup olduğu bilinen sohbette kabul edilir.
    private val knownGroups = HashSet<String>()

    // Son indirmede gönderenin onayını bekleyenler; grup eşitlemesinin buldukları bunlara eklenir.
    private val waiting = HashSet<String>()

    private val _foreground = MutableStateFlow(false)
    /** Uygulama ekranda mı? Arka plandayken gelen mesaj okunmuş sayılmaz. */
    val foreground: StateFlow<Boolean> = _foreground

    private val _blocked = MutableStateFlow<Set<String>>(emptySet())
    /** Cihazı onay beklediği için mesajı açılmayan gönderenler; mesajları sunucuda durur. */
    val blocked: StateFlow<Set<String>> = _blocked

    fun setForeground(value: Boolean) { _foreground.value = value }

    /**
     * Bekleyen mesajları indirir, çözer, kaydeder ve sunucuya alındı bildirir.
     * `false`: bu cihazda şifreleme hazır değil ya da sunucuya ulaşılamadı.
     */
    suspend fun sync(context: Context, accessToken: String, userId: String): Boolean = withContext(Dispatchers.IO) {
        // Cihaz kimliği olmadan istenirse sunucu öteki cihazların kopyalarını da verir ve siler.
        if (!E2ee.attach(context, accessToken, userId)) return@withContext false
        try {
            mutex.withLock { syncAll() }
            PhotoBox.fetchWaiting(accessToken, userId)
            true
        } catch (e: E2eeException) {
            false
        }
    }

    /**
     * Grup durumunu değiştirebilen ya da okuyabilen işler. Akış arada bekleyen mesajları
     * indirebilir; iki kilit de burada alınır.
     */
    internal suspend fun <T> withGroups(block: (GroupEngine) -> T): T =
        withContext(Dispatchers.IO) { mutex.withLock { E2ee.withEngine(block) } }

    /** Gruptan ayrılır. Şifrelemesi açılamayan cihaz da grupta kalmaya mahkûm olmamalı. */
    suspend fun leave(accessToken: String, userId: String, conversationId: String) {
        if (E2ee.storeOf(userId) != null) return withGroups { it.leave(conversationId) }
        val api = Apis.messaging(accessToken)
        try {
            when (val r = api.removeMember(conversationId, userId)) {
                is ApiResult.Success -> Unit
                is ApiResult.Error -> throw refused(r)
                is ApiResult.Failure -> throw E2eeNetworkException("Bağlantı hatası. Gruptan ayrılınamadı.")
            }
        } finally {
            api.close()
        }
    }

    // Grupların anahtarı mesajlardan sonra ilerletilir; indirmeyi bu yüzden akış başlatır.
    private suspend fun syncAll() {
        val more = E2ee.withEngine { it.sync() }
        _blocked.value = waiting + more
    }

    /** Yalnızca ortak grup akışının içinden, iki kilit de tutulurken çağrılır. */
    internal suspend fun drain(store: SecureStore, api: MessagingApi, userId: String): Boolean {
        waiting.clear()
        PhotoBox.startRound()
        var after = 0L
        while (true) {
            // Sunucu sayfayı boyuta göre kısaltabilir ve eskisi imleci tanımaz; bitiş yalnızca yeni satır kalmamasıdır.
            val page = (api.pendingMessages(PAGE, after) as? ApiResult.Success)?.value?.filter { it.seq > after }
                ?: return false
            if (page.isEmpty()) break
            after = page.maxOf { it.seq }
            val done = ArrayList<Long>(page.size)
            var interrupted = false
            for (row in page) {
                try {
                    save(store, api, row, userId)
                    if (!PhotoBox.mustWait(store, row.id, row.seq)) done += row.seq
                } catch (e: NeedsApprovalException) {
                    // Mesaj sunucuda bekler; öteki sohbetlerin mesajlarını durdurmaz. Grupta onay
                    // bekleyen, yazan olmayabilir; onu grup eşitlemesi bildirir.
                    if (!isGroupEnvelope(row.content)) waiting += row.senderId
                } catch (e: E2eeException) {
                    interrupted = true
                    break
                }
            }
            // Sıra önemli: mesaj → grup durumu → alındı. Arada kapanırsa mesaj yeniden çözülebilir.
            try {
                E2ee.withEngine { it.save() }
            } catch (e: E2eeException) {
                return false
            }
            // Alındı bildirilemezse mesaj sunucuda kalır ve sonraki eşitlemede yeniden gelir.
            if (done.isNotEmpty() && api.ackMessages(done) !is ApiResult.Success) return false
            if (interrupted) return false
        }
        return true
    }

    private suspend fun save(store: SecureStore, api: MessagingApi, row: PendingMessageDto, userId: String) {
        val local = store.messages.get(row.id, store)
        // Gönderen, kendi mesajını bile başka bir sohbete taşıyamaz.
        if (local != null && local.message.conversationId != row.conversationId) return
        if (row.deletedAt != null) {
            // Silmenin sahibi burada doğrulanır; sunucu teslim ettiği mesajı saklamaz.
            if (local?.message?.senderId == row.senderId) remove(store, row.id)
            return
        }
        if (local != null && (local.message.senderId != row.senderId || (row.editedAt == null && local.readable))) return

        val direct = isDirect(api, row.conversationId, userId)
        if (isGroupEnvelope(row.content)) {
            // Grup zarfı birebir çözücüye hiç verilmez: o, sohbeti birebir diye sabitlerdi.
            if (direct == true) return write(store, row, local, userId, null)
            E2ee.receiveGroup(row.senderId, row.conversationId, row.id, row.content) { item ->
                write(store, row, local, userId, item?.takeIf { it.isText })
            }
            return
        }
        if (isSealed(row.content)) {
            // Gruba konan birebir zarf açılırsa grup birebir diye sabitlenir ve bir daha kullanılamaz.
            if (direct == false) return write(store, row, local, userId, null)
            E2ee.receive(row.senderId, row.conversationId, row.id, row.content) { item ->
                write(store, row, local, userId, item?.takeIf { it.isText })
            }
            return
        }
        // Şifreli sohbette açık metin: sunucu kendi yazdığını karşı tarafınmış gibi gösteremesin.
        if (direct != false || E2ee.isGroupEncrypted(row.conversationId)) return write(store, row, local, userId, null)
        val at = MessageDb.parseMillis(row.editedAt ?: row.createdAt)
        put(store, row, local, userId, row.content, row.editedAt, at)
    }

    private val OpenedItem.isText get() = kind == ItemKind.MESSAGE || kind == ItemKind.EDIT

    private fun write(store: SecureStore, row: PendingMessageDto, local: StoredMessage?, userId: String, item: OpenedItem?) {
        if (item == null) return put(store, row, local, userId, "", null, 0)
        val editedAt = if (item.kind == ItemKind.EDIT) row.editedAt ?: iso(item.sentAtMs) else null
        put(store, row, local, userId, item.body, editedAt, item.sentAtMs)
    }

    private fun put(
        store: SecureStore, row: PendingMessageDto, local: StoredMessage?, userId: String,
        content: String, editedAt: String?, written: Long,
    ) {
        if (local == null) {
            val msg = MessageDto(row.id, row.conversationId, row.senderId, content, row.createdAt, editedAt)
            store.messages.insert(StoredMessage(msg, row.unread && row.senderId != userId, written), store)
        } else if (written > local.written) {
            // Eski bir sürüm yeniymiş gibi gelirse yok sayılır.
            store.photos.delete(row.id)
            store.messages.update(row.id, content, editedAt, written, store)
        }
    }

    /** Listede olmayan sohbette (çıkarıldığımız grup) `null`. */
    private suspend fun isDirect(api: MessagingApi, conversationId: String, userId: String): Boolean? {
        if (E2ee.isKnownDirect(conversationId)) return true
        if (conversationId in knownGroups) return false
        val list = (api.listConversations() as? ApiResult.Success)?.value ?: throw E2eeNetworkException()
        list.forEach { c ->
            val peer = c.otherUserId
            if (c.isGroup) knownGroups += c.id
            else if (peer != null && peer != userId) {
                try {
                    E2ee.rememberDirect(c.id, peer)
                } catch (e: E2eeNetworkException) {
                    throw e
                } catch (_: E2eeException) {
                    // Sohbet başka birine sabitlenmiş: ilk kayıt geçerli kalır, diğer mesajlar bekletilmez.
                }
            }
        }
        return when {
            E2ee.isKnownDirect(conversationId) -> true
            conversationId in knownGroups -> false
            // Birebir ama sabitlenemedi: yalnızca birebir zarf kabul edilir.
            list.any { it.id == conversationId } -> true
            else -> null
        }
    }

    // ───────────── Gönderme ─────────────

    /** Aynı mesajın yeniden denemesi aynı [id] ile yapılır; iki kez iletilmez. */
    suspend fun send(
        accessToken: String, userId: String, conversationId: String, peerUserId: String?, isGroup: Boolean,
        id: String, typed: String,
    ) = withContext(Dispatchers.IO) {
        val text = textBody(typed)
        val store = readyStore(userId)
        val now = System.currentTimeMillis()
        val item = Item(ItemKind.MESSAGE, conversationId, id, text, now)
        val api = Apis.messaging(accessToken)
        val sent = try {
            when (val r = post(item, peerUserId, isGroup) { api.sendMessage(conversationId, id, it) }) {
                is ApiResult.Success -> r.value
                // Önceki deneme ulaşmış ama yanıtı kaybolmuş.
                is ApiResult.Error ->
                    if (r.code == 409) MessageDto(id, conversationId, userId, text, iso(now)) else throw refused(r)
                is ApiResult.Failure -> throw E2eeException("Bağlantı hatası. Mesaj gönderilmedi.")
            }
        } finally {
            api.close()
        }
        mutex.withLock {
            store.messages.insert(StoredMessage(sent.copy(content = text, editedAt = null), false, now), store)
        }
    }

    suspend fun edit(
        accessToken: String, userId: String, message: MessageDto, peerUserId: String?, isGroup: Boolean, typed: String,
    ) = withContext(Dispatchers.IO) {
        val text = textBody(typed)
        val store = readyStore(userId)
        val previous = mutex.withLock { store.messages.get(message.id, store) }?.written ?: 0
        // Saat geri alınmış olsa bile düzenleme öncekinden yeni sayılmalı.
        val at = maxOf(System.currentTimeMillis(), previous + 1)
        val item = Item(ItemKind.EDIT, message.conversationId, message.id, text, at)
        val api = Apis.messaging(accessToken)
        try {
            when (val r = post(item, peerUserId, isGroup) { api.editMessage(message.id, message.conversationId, it) }) {
                is ApiResult.Success -> Unit
                is ApiResult.Error -> throw refused(r)
                is ApiResult.Failure -> throw E2eeException("Bağlantı hatası. Düzenleme gönderilmedi.")
            }
        } finally {
            api.close()
        }
        mutex.withLock { store.messages.update(message.id, text, iso(at), at, store) }
    }

    suspend fun delete(accessToken: String, userId: String, message: MessageDto) = withContext(Dispatchers.IO) {
        val store = readyStore(userId)
        val api = Apis.messaging(accessToken)
        try {
            when (val r = api.deleteMessage(message.id, message.conversationId)) {
                is ApiResult.Success -> Unit
                is ApiResult.Error -> if (r.code != 404) throw refused(r)
                is ApiResult.Failure -> throw E2eeException("Bağlantı hatası. Mesaj silinmedi.")
            }
        } finally {
            api.close()
        }
        mutex.withLock { remove(store, message.id) }
    }

    // Önce fotoğraf: arada kapanırsa geride sahipsiz dosya kalmaz.
    private fun remove(store: SecureStore, id: String) {
        store.photos.delete(id)
        store.messages.delete(id)
    }

    /** Şifreli gruba ortak akıştan, ötekilere doğrudan gönderir. */
    internal suspend fun <T> post(
        item: Item, peerUserId: String?, isGroup: Boolean, request: suspend (String) -> ApiResult<T>,
    ): ApiResult<T> {
        if (!E2ee.isGroupEncrypted(item.conversationId)) {
            val direct = request(seal(item, peerUserId, isGroup))
            val switched = direct is ApiResult.Error && direct.code == 400 && direct.errorKey == "encryption_required"
            if (!switched || E2ee.isKnownDirect(item.conversationId)) return direct
            // Grup biz öğrenmeden şifreliye çevrilmiş.
            mutex.withLock { syncAll() }
            if (!E2ee.isGroupEncrypted(item.conversationId)) return direct
        }
        var outcome: ApiResult<T>? = null
        val sender = object : GroupPost {
            override fun post(content: String): String = fromCore {
                val reply = request(content)
                // Anahtarı eskimiş gönderimi akış kendisi yineler; ötekiler olduğu gibi döner.
                if (reply is ApiResult.Error && reply.errorKey in RETRIED) {
                    throw FlowException.Refused(reply.code.toUShort(), reply.errorKey.orEmpty())
                }
                outcome = reply
                ""
            }
        }
        withGroups { it.send(item, sender) }
        return outcome ?: throw E2eeException("Mesaj gönderilemedi. Tekrar dene.")
    }

    private suspend fun seal(item: Item, peerUserId: String?, isGroup: Boolean): String {
        val id = item.conversationId
        if (SendPolicy.allowsPlaintext(isGroup, E2ee.isKnownDirect(id), E2ee.isGroupEncrypted(id))) return item.body
        val peer = peerUserId ?: throw E2eeException("Sohbet bilgisi alınamadı, tekrar dene.")
        return E2ee.seal(peer, item.kind, id, item.id, item.body, item.sentAtMs)
    }

    internal fun readyStore(userId: String): SecureStore =
        E2ee.storeOf(userId) ?: throw E2eeException("Bu cihazda şifreleme hazır değil. Gönderilmedi.")

    private fun refused(r: ApiResult.Error) = E2eeException("Sunucu kabul etmedi (HTTP ${r.code}).")

    private fun iso(ms: Long): String = Instant.ofEpochMilli(ms).toString()

    // ───────────── Okuma ─────────────

    suspend fun page(userId: String, conversationId: String, limit: Int = 500): List<MessageDto>? =
        withStore(userId) { s -> s.messages.page(conversationId, limit, s).map { it.message } }

    suspend fun summary(userId: String, conversationId: String): Summary? = withStore(userId) { s ->
        Summary(s.messages.page(conversationId, 1, s).lastOrNull()?.message, s.messages.unreadCount(conversationId))
    }

    suspend fun markRead(userId: String, conversationId: String) {
        withStore(userId) { it.messages.markRead(conversationId) }
    }

    /** Okunmamış ve henüz bildirimi gösterilmemiş mesajlar; dönenler gösterilmiş sayılır. */
    suspend fun takeUnnotified(userId: String): List<MessageDto> =
        withStore(userId) { s -> s.messages.takeUnnotified(s).map { it.message } } ?: emptyList()

    /** Cihazda mesajı duran sohbetler. */
    suspend fun conversations(userId: String): Set<String> =
        withStore(userId) { s -> s.messages.conversations() } ?: emptySet()

    /** Silinen ya da çıkılan grubun mesajları görünmeden cihazda kalmasın. */
    suspend fun forget(userId: String, conversationIds: Collection<String>) {
        if (conversationIds.isEmpty()) return
        withStore(userId) { s ->
            conversationIds.forEach { conversation ->
                s.messages.idsOf(conversation).forEach(s.photos::delete)
                s.messages.deleteConversation(conversation)
            }
        }
    }

    internal suspend fun <T> withStore(userId: String, block: (SecureStore) -> T): T? = withContext(Dispatchers.IO) {
        val store = E2ee.storeOf(userId) ?: return@withContext null
        mutex.withLock { block(store) }
    }
}
