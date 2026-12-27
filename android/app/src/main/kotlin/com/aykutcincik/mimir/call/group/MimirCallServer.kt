package com.aykutcincik.mimir.call.group

import com.aykutcincik.mimir.crypto.E2ee
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.crypto.NeedsApprovalException
import com.aykutcincik.mimir.crypto.ffi.Participant
import com.aykutcincik.mimir.crypto.ffi.SendOutcome
import com.aykutcincik.mimir.crypto.ffi.SignalKind
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.RoomApi
import org.json.JSONObject
import org.json.JSONTokener

fun callState(body: String): List<Participant> =
    (JSONTokener(body).nextValue() as? JSONObject)?.let(GroupCallWire::participants) ?: emptyList()

/**
 * 404 yeniden katılmayı gerektirir; `replaced` ve `ended` ise katılmamayı: hesap aramaya başka cihazdan
 * girmiştir ya da birebir arama bitmiştir.
 */
fun beatReply(reply: ApiResult<String>): BeatReply = when (reply) {
    is ApiResult.Success -> BeatReply.Alive(callState(reply.value))
    is ApiResult.Error -> {
        val code = reply.errorKey
        when {
            reply.code == 404 && (code == "replaced" || code == "ended") -> BeatReply.Refused(code)
            reply.code == 404 -> BeatReply.Gone
            reply.code == 409 && (code == "camera_full" || code == "screen_busy") -> BeatReply.Refused(code)
            else -> BeatReply.Failed
        }
    }
    is ApiResult.Failure -> BeatReply.Failed
}

/** Aramanın Mimir sunucusundaki yüzü. */
class MimirCallServer(private val api: RoomApi, private val conversationId: String) : GroupCallServer {
    private val root = "api/groups/$conversationId/call"

    override suspend fun join(session: String): JoinReply = when (val reply = api.send("POST", "$root/$session")) {
        is ApiResult.Success -> JoinReply.Joined(callState(reply.value))
        is ApiResult.Error -> {
            val text = reply.message ?: when {
                reply.errorKey == "call_full" -> "Arama dolu. En fazla 8 kişi konuşabilir."
                reply.errorKey == "ended" -> "Arama bitti."
                reply.code == 404 -> "Bu arama artık açılamıyor."
                reply.code == 429 -> "Çok hızlı gidiyorsun, biraz bekle."
                else -> "Sunucu isteği reddetti (${reply.code})."
            }
            if (reply.code == 429 || reply.code >= 500) JoinReply.Offline(text) else JoinReply.Refused(text)
        }
        is ApiResult.Failure -> JoinReply.Offline("Sunucuya ulaşılamadı. Bağlantını kontrol et.")
    }

    override suspend fun beat(session: String, muted: Boolean, camera: Boolean, screen: Boolean): BeatReply {
        val body = JSONObject().put("muted", muted).put("camera", camera).put("screen", screen).toString()
        return beatReply(api.send("PUT", "$root/$session", body))
    }

    override suspend fun leave(session: String) {
        api.send("DELETE", "$root/$session")
    }

    override suspend fun send(session: String, toUser: String, toSession: String, kind: SignalKind, body: String): SendOutcome {
        val sealed = try {
            if (!E2ee.mayCall(conversationId, toUser)) return SendOutcome.FAILED
            val wrapped = GroupCallWire.wrap(session, toSession, body)
            E2ee.seal(toUser, GroupCallWire.kind(kind), conversationId, session, wrapped, System.currentTimeMillis())
        } catch (e: NeedsApprovalException) {
            return SendOutcome.NEEDS_APPROVAL
        } catch (e: E2eeException) {
            return SendOutcome.FAILED
        }
        val request = JSONObject().put("toSessionId", toSession).put("payload", sealed).toString()
        val reply = api.send("POST", "$root/$session/signal", request)
        return if (reply is ApiResult.Success) SendOutcome.SENT else SendOutcome.FAILED
    }
}
