package com.aykutcincik.mimir.call

import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

data class RingingCall(val conversationId: String, val callerId: String, val caller: String, val atMs: Long)

fun ringingCall(value: JSONObject): RingingCall? {
    val conversation = value.optString("conversationId").ifBlank { return null }
    return RingingCall(conversation, value.optString("callerId"), value.optString("callerUsername"), value.optLong("atMs"))
}

/** Okunamayan yanıt `null`; boş liste "kimse aramıyor" demektir ve zili susturur. */
fun ringingCalls(body: String): List<RingingCall>? {
    val list = runCatching { JSONTokener(body).nextValue() as? JSONArray }.getOrNull() ?: return null
    return (0 until list.length()).mapNotNull { list.optJSONObject(it)?.let(::ringingCall) }
}

/** Biten birebir aramanın aramadakine söylenecek nedeni. */
fun settledText(reason: String, name: String): String? = when (reason) {
    "declined" -> "$name aramayı reddetti."
    "missed" -> "$name yanıt vermedi."
    "ended" -> "$name ile arama bitti."
    else -> null
}

/**
 * Çalan aramaların defteri. Haber canlı bağlantıdan, listeden ya da ikisinden birden gelebilir;
 * sırası karışsa da kapanan arama yeniden çalmaz. Tek iş parçacığında kullanılır.
 */
class RingBook(private val now: () -> Long) {
    private class Rung(val call: RingingCall, val since: Long)

    private val ringing = ArrayList<Rung>()
    /** Listeden düştü ama nedeni henüz bilinmiyor. */
    private val lost = ArrayList<RingingCall>()
    private val closed = ArrayDeque<RingingCall>()

    val calls: List<RingingCall> get() = ringing.map { it.call }

    fun add(call: RingingCall) {
        if (closed.any { it.same(call) } || ringing.any { it.call.same(call) }) return
        // Aynı kişi kapatıp yeniden aradıysa eskisinin yerini alır.
        ringing.removeAll { it.call.at(call.conversationId) }
        lost.removeAll { it.same(call) }
        ringing += Rung(call, now())
    }

    /** Sunucunun güncel listesi. Nedeni söylenmeden düşenleri döndürür. */
    fun list(fresh: List<RingingCall>): List<RingingCall> {
        val gone = calls.filter { old -> fresh.none { it.same(old) } }
        ringing.removeAll { it.call in gone }
        lost += gone
        fresh.forEach(::add)
        return gone
    }

    /** Aramanın nedeni öğrenildi ya da kullanıcı seçti. Çalmıyorduysa `null`. */
    fun close(conversationId: String): RingingCall? {
        val call = calls.firstOrNull { it.at(conversationId) } ?: lost.firstOrNull { it.at(conversationId) } ?: return null
        shut(call)
        return call
    }

    /** Düşen aramanın nedeni bu arada öğrenilmediyse `true`. */
    fun unexplained(call: RingingCall): Boolean = lost.any { it.same(call) }.also { if (it) shut(call) }

    /** Sunucuya ulaşılamasa da zil sonsuza dek çalmaz. */
    fun expire(): List<RingingCall> {
        val old = ringing.filter { now() - it.since >= RING_MS }.map { it.call }
        old.forEach(::shut)
        return old
    }

    private fun shut(call: RingingCall) {
        ringing.removeAll { it.call.same(call) }
        lost.removeAll { it.same(call) }
        closed.addLast(call)
        if (closed.size > REMEMBERED) closed.removeFirst()
    }

    private fun RingingCall.at(conversation: String) = conversationId.equals(conversation, ignoreCase = true)
    private fun RingingCall.same(other: RingingCall) = at(other.conversationId) && atMs == other.atMs

    companion object {
        /** Sunucu 45 saniyede vazgeçer; haberi biraz gecikebilir. */
        const val RING_MS = 50_000L
        private const val REMEMBERED = 16
    }
}
