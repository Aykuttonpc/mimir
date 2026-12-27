package com.aykutcincik.mimir.crypto

import android.util.Log
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.crypto.ffi.FlowException
import com.aykutcincik.mimir.crypto.ffi.GroupHost
import com.aykutcincik.mimir.crypto.ffi.GroupNotice
import com.aykutcincik.mimir.crypto.ffi.StatePart
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.MessageDto
import kotlinx.coroutines.runBlocking
import java.time.Instant
import kotlin.coroutines.AbstractCoroutineContextElement
import kotlin.coroutines.CoroutineContext

/**
 * Bu iş, şifreleme kilidini zaten tutan bir çekirdek çağrısının içinden geliyor.
 * Kilit yeniden alınmaya çalışılırsa uygulama kendini kilitler.
 */
internal class Held : AbstractCoroutineContextElement(Held) {
    companion object Key : CoroutineContext.Key<Held>
}

/** Çekirdeğin eşzamanlı isteğini yürütür; dışarı yalnızca çekirdeğin tanıdığı hatayı çıkarır. */
internal fun <T> fromCore(block: suspend () -> T): T = try {
    runBlocking(Held()) { block() }
} catch (e: FlowException) {
    throw e
} catch (e: NeedsApprovalException) {
    throw FlowException.NeedsApproval()
} catch (e: E2eeNetworkException) {
    throw FlowException.Network()
} catch (e: Exception) {
    Log.e("MimirE2ee", "grup işi yarım kaldı", e)
    throw FlowException.Host(e.javaClass.simpleName)
}

internal fun <T> ApiResult<T>.orFlow(): T = when (this) {
    is ApiResult.Success -> value
    is ApiResult.Error -> throw FlowException.Refused(code.toUShort(), errorKey.orEmpty())
    is ApiResult.Failure -> throw FlowException.Network()
}

/** Ortak grup akışının (`crypto/src/group_flow.rs`) Android'deki ağı, deposu ve rehberi. */
internal class GroupLink(
    private val userId: String,
    private val store: SecureStore,
    accessToken: String,
    private val directory: suspend (userId: String, force: Boolean) -> Unit,
) : GroupHost {
    private val api = Apis.groups(accessToken)
    private val messaging = Apis.messaging(accessToken)

    override fun request(method: String, path: String, body: String?): String =
        fromCore { api.send(method, path, body).orFlow() }

    override fun save(parts: List<StatePart>) = fromCore { store.groups.save(parts) }

    override fun refreshDirectory(userId: String, force: Boolean) = fromCore { directory(userId, force) }

    override fun drain() = fromCore {
        if (!MessageBox.drain(store, messaging, userId)) throw FlowException.Network()
    }

    // Ekranlar listeyi kendileri yeniler; burada saklanan bir kopya yok.
    override fun refreshConversations() = Unit

    override fun names(): Map<String, String> = fromCore { store.groups.names(store) }

    override fun rememberNames(names: Map<String, String>) = fromCore { store.groups.rememberNames(names, store) }

    override fun note(notice: GroupNotice) = fromCore {
        val at = notice.createdAt ?: Instant.now().toString()
        val row = MessageDto(notice.id, notice.conversationId, notice.byUserId, notice.body, at)
        store.messages.insert(StoredMessage(row, unread = false, written = MessageDb.parseMillis(at)), store)
    }

    fun close() {
        api.close()
        messaging.close()
    }
}

/** Grup hatalarının kullanıcıya görünen hali. */
internal fun FlowException.toE2ee(): E2eeException = when (this) {
    is FlowException.Network -> E2eeNetworkException("Sunucuya ulaşılamadı. Bağlantını kontrol edip tekrar dene.")
    is FlowException.NeedsApproval ->
        NeedsApprovalException("Gruptaki birinin yeni ya da değişmiş bir cihazı var. Önce onu onayla.")
    is FlowException.NoDevices ->
        E2eeException("Bu kişinin şifreli mesaj alabilen bir cihazı yok. Uygulamaya girince eklenebilir.")
    is FlowException.NotReady ->
        E2eeException("Grup henüz şifrelenemiyor. Uygulamasını güncellemesi beklenenler: $names")
    is FlowException.NotJoined ->
        E2eeException("Bu cihaz grubun anahtarını bekliyor. Grup yöneticisi ya da öteki cihazın açılınca kendiliğinden gelir.")
    is FlowException.Refused -> E2eeException(refusal(status.toInt(), code))
    is FlowException.Group -> {
        Log.w("MimirE2ee", "grup çekirdeği reddetti: ${kind.javaClass.simpleName}")
        E2eeException("Grup şifrelemesi bu işi tamamlayamadı. Tekrar dene.")
    }
    is FlowException.Host -> E2eeException("Şifreleme durumu bu cihaza yazılamadı. Boş yer olup olmadığına bak.")
}

private fun refusal(status: Int, code: String): String = when (code) {
    "not_friends" -> "Gruba yalnızca arkadaşlarını ekleyebilirsin."
    "already_member" -> "Bu kişi zaten grupta."
    "encrypted_groups_unsupported" -> "Sunucu henüz şifreli grup açamıyor. Grup kurulmadı."
    "group_too_large", "group_full" -> "Grup dolu. En fazla 50 kişi olabilir."
    "owner_cannot_leave_or_be_removed" -> "Grubun sahibi gruptan çıkarılamaz."
    "device_list_changed", "group_not_ready" -> "Bu sırada bir üyenin cihazları değişti. Yeniden dene."
    "stale_epoch", "rekey_required" -> "Grubun anahtarı bu sırada değişti. Tekrar dene."
    "not_in_group" -> "Bu cihaz grubun anahtarını bekliyor. Grup yöneticisi ya da öteki cihazın açılınca kendiliğinden gelir."
    else -> when (status) {
        403 -> "Bu işlem için yetkin yok."
        404 -> "Grup ya da kişi bulunamadı."
        426 -> "Bu sürüm artık desteklenmiyor. Mimir'i güncelle."
        else -> "Sunucu kabul etmedi (HTTP $status)."
    }
}
