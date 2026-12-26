package com.aykutcincik.mimir.call

import com.aykutcincik.mimir.crypto.E2ee
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.crypto.ffi.ItemKind
import com.aykutcincik.mimir.crypto.ffi.OpenedItem
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

/**
 * Arama sinyalini şifreler ve doğru aramaya ait olduğunu denetler. Ses yolunun anahtar
 * parmak izi teklif ve cevabın içindedir; bunları değiştirebilen sunucu araya girebilirdi.
 */
object CallCrypto {
    private const val OFFER_LIFETIME_MS = 2 * 60_000L

    private class Link(val callId: String, val device: String)

    // Hepsi karşı kullanıcı kimliğiyle anahtarlanır.
    private val outgoing = ConcurrentHashMap<String, String>()
    private val ringing = ConcurrentHashMap<String, Link>()
    private val active = ConcurrentHashMap<String, Link>()

    suspend fun sealOffer(peerId: String, sdp: String): String {
        val callId = UUID.randomUUID().toString()
        active.remove(peerId)
        outgoing[peerId] = callId
        return E2ee.seal(peerId, ItemKind.CALL_OFFER, callId, callId, sdp, System.currentTimeMillis())
    }

    /** Aynı teklifin ikinci kopyası ya da süresi geçmişi `null` döner. */
    suspend fun openOffer(callerId: String, payload: String): String? {
        val item = open(callerId, payload, ItemKind.CALL_OFFER) ?: return null
        if (System.currentTimeMillis() - item.sentAtMs > OFFER_LIFETIME_MS) return null
        ringing[callerId] = Link(item.id, item.senderDevice)
        return item.body
    }

    /** Kullanıcı aramayı açtı: bundan sonrası yalnızca arayan cihaza gider. */
    fun accept(callerId: String) {
        ringing.remove(callerId)?.let { active[callerId] = it }
    }

    suspend fun sealAnswer(peerId: String, sdp: String): String = sealTo(peerId, ItemKind.CALL_ANSWER, sdp)

    suspend fun openAnswer(peerId: String, payload: String): String? {
        val item = open(peerId, payload, ItemKind.CALL_ANSWER) ?: return null
        // İlk cevap geçerlidir; öteki cihazın geç cevabı süren aramayı bozmasın.
        if (!outgoing.remove(peerId, item.id)) return null
        active[peerId] = Link(item.id, item.senderDevice)
        return item.body
    }

    suspend fun sealIce(peerId: String, candidate: String): String = sealTo(peerId, ItemKind.CALL_ICE, candidate)

    suspend fun openIce(peerId: String, payload: String): String? {
        val item = open(peerId, payload, ItemKind.CALL_ICE) ?: return null
        val link = active[peerId]
        val current = link != null && link.callId == item.id && link.device == item.senderDevice
        // Karşı tarafın adayı cevabından önce varabilir.
        return item.body.takeIf { current || outgoing[peerId] == item.id }
    }

    private suspend fun sealTo(peerId: String, kind: ItemKind, body: String): String {
        val link = active[peerId] ?: throw E2eeException("Arama artık geçerli değil.")
        return E2ee.seal(peerId, kind, link.callId, link.callId, body, System.currentTimeMillis(), link.device)
    }

    private suspend fun open(peerId: String, payload: String, kind: ItemKind): OpenedItem? =
        E2ee.openCall(peerId, payload)?.takeIf { it.kind == kind }
}
