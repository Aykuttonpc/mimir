package com.aykutcincik.mimir.call

import com.aykutcincik.mimir.call.group.BeatReply
import com.aykutcincik.mimir.call.group.GroupCallEngine
import com.aykutcincik.mimir.call.group.GroupCallServer
import com.aykutcincik.mimir.call.group.JoinReply
import com.aykutcincik.mimir.crypto.ffi.Participant
import com.aykutcincik.mimir.crypto.ffi.SendOutcome
import com.aykutcincik.mimir.crypto.ffi.SignalKind

/** Sunucunun arama kurallarını bellekte uygular; sinyalleri karşıdaki motora elden taşır. */
class SahteArama(private val boz: (String) -> String = { it }) {
    private val katilanlar = LinkedHashMap<String, Participant>()
    private val motorlar = LinkedHashMap<String, GroupCallEngine>()

    fun ekle(kisi: String, motor: GroupCallEngine) = synchronized(this) { motorlar[kisi] = motor }

    private fun degisti(islem: () -> Unit): List<Participant> = synchronized(this) {
        islem()
        katilanlar.values.toList().also { liste -> motorlar.values.forEach { it.roster(liste) } }
    }

    fun sunucu(kisi: String) = object : GroupCallServer {
        override suspend fun join(session: String) = JoinReply.Joined(
            degisti { katilanlar[session] = Participant(kisi, kisi, session, muted = false, camera = false, screen = false) },
        )

        override suspend fun beat(session: String, muted: Boolean, camera: Boolean, screen: Boolean): BeatReply {
            synchronized(this@SahteArama) {
                if (session !in katilanlar) return BeatReply.Gone
                if (screen && katilanlar.any { it.key != session && it.value.screen }) return BeatReply.Refused("screen_busy")
            }
            return BeatReply.Alive(degisti { katilanlar[session] = Participant(kisi, kisi, session, muted, camera, screen) })
        }

        override suspend fun leave(session: String) {
            degisti { katilanlar.remove(session) }
        }

        override suspend fun send(session: String, toUser: String, toSession: String, kind: SignalKind, body: String): SendOutcome {
            val hedef = synchronized(this@SahteArama) { motorlar[toUser] } ?: return SendOutcome.FAILED
            hedef.signal(toSession, kisi, session, boz(body))
            return SendOutcome.SENT
        }
    }
}
