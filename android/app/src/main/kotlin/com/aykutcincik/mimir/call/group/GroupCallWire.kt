package com.aykutcincik.mimir.call.group

import com.aykutcincik.mimir.crypto.ffi.ItemKind
import com.aykutcincik.mimir.crypto.ffi.Participant
import com.aykutcincik.mimir.crypto.ffi.SignalKind
import org.json.JSONObject

/** Sunucunun arama bildirimleri ve mühürlenen sinyalin biçimi. */
object GroupCallWire {
    class Signal(val fromUser: String, val fromSession: String, val toSession: String, val body: String)

    fun participants(state: JSONObject): List<Participant> {
        val list = state.optJSONArray("participants") ?: return emptyList()
        return (0 until list.length()).mapNotNull { list.optJSONObject(it) }.map {
            Participant(
                userId = it.optString("userId"),
                username = it.optString("username"),
                sessionId = it.optString("sessionId"),
                muted = it.optBoolean("muted"),
                camera = it.optBoolean("camera"),
                screen = it.optBoolean("screen"),
            )
        }
    }

    fun kind(kind: SignalKind) = when (kind) {
        SignalKind.OFFER -> ItemKind.CALL_OFFER
        SignalKind.ANSWER -> ItemKind.CALL_ANSWER
        SignalKind.STATE -> ItemKind.CALL_ICE
    }

    fun wrap(from: String, to: String, signal: String): String =
        JSONObject().put("from", from).put("to", to).put("signal", JSONObject(signal)).toString()

    /**
     * Çözülen sinyali, sunucunun zarfın dışında söyledikleriyle karşılaştırır:
     * eski bir teklif yeni aramaya, bir kişininki ötekine yapıştırılamasın.
     */
    fun unwrap(event: JSONObject, kind: ItemKind, conversationId: String, body: String): Signal? {
        val from = event.optString("fromSessionId")
        val to = event.optString("toSessionId")
        val inner = runCatching { JSONObject(body) }.getOrNull() ?: return null
        val signal = inner.optJSONObject("signal") ?: return null
        val expected = when (kind) {
            ItemKind.CALL_OFFER -> "offer"
            ItemKind.CALL_ANSWER -> "answer"
            ItemKind.CALL_ICE -> "state"
            else -> return null
        }
        val genuine = from.isNotEmpty() && to.isNotEmpty() &&
            conversationId.equals(event.optString("conversationId"), ignoreCase = true) &&
            inner.optString("from").equals(from, ignoreCase = true) &&
            inner.optString("to").equals(to, ignoreCase = true) &&
            signal.optString("type") == expected
        return if (genuine) Signal(event.optString("fromUserId"), from, to, signal.toString()) else null
    }
}
