package com.aykutcincik.mimir.push

import android.util.Log
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.call.CallCrypto
import com.aykutcincik.mimir.call.CallManager
import com.aykutcincik.mimir.call.webrtc.session.CallSession
import com.aykutcincik.mimir.crypto.E2ee
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.crypto.MessageBox
import com.aykutcincik.mimir.crypto.NeedsApprovalException
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.TokenKeeper
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import org.json.JSONObject
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull

// Push içerik taşımaz; gelen işaret üzerine bekleyen mesajlar indirilir ve bildirim cihazda üretilir.
class MimirFcmService : FirebaseMessagingService() {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    // Android süreci bu metot dönünce durdurabilir; iş burada bitirilir.
    override fun onMessageReceived(message: RemoteMessage) {
        val type = message.data["type"]
        runBlocking {
            withTimeoutOrNull(WORK_LIMIT_MS) {
                when (type) {
                    "callOffer" -> receiveCall()
                    "newMessage" -> receiveMessages()
                    "pomodoro" -> receiveNotice()
                }
            }
        }
    }

    // Push kimin aradığını söylemez; şifreli teklif sunucudan alınıp cihazda açılır.
    private suspend fun receiveCall() {
        val ctx = applicationContext
        val saved = (TokenKeeper.current(ctx) as? ApiResult.Success)?.value ?: return
        if (!E2ee.attach(ctx, saved.accessToken, saved.userId)) return
        val offer = (Apis.call(saved.accessToken).pendingOffer() as? ApiResult.Success)?.value ?: return
        val sdp = try {
            CallCrypto.openOffer(offer.callerId, offer.sdpOffer)
        } catch (e: NeedsApprovalException) {
            Notifications.showNewMessage(
                ctx, "", offer.callerUsername, "Seni aradı; güvenlik kodu değiştiği için arama engellendi.",
            )
            return
        } catch (e: E2eeException) {
            Log.w(TAG, "arama teklifi açılamadı: ${e.message}")
            return
        }
        if (sdp != null) CallManager.injectIncomingOffer(offer.callerId, offer.callerUsername, sdp)

        // Teklifi açık bağlantı bizden önce açmış olabilir; o zaman oturum zaten çalıyordur.
        val state = CallManager.state.value
        val ringing = (state as? CallSession.State.Incoming)?.peerId == offer.callerId
        val idle = state is CallSession.State.Idle || state is CallSession.State.Ended
        if (!MessageBox.foreground.value && (ringing || (sdp != null && idle))) {
            Notifications.showIncomingCall(ctx, offer.callerId, offer.callerUsername)
        }
    }

    private suspend fun receiveNotice() {
        val ctx = applicationContext
        val saved = (TokenKeeper.current(ctx) as? ApiResult.Success)?.value ?: return
        val api = Apis.room(saved.accessToken)
        val reply = (api.send("GET", "api/pomodoro/notice") as? ApiResult.Success)?.value
        api.close()
        val notice = reply?.let { runCatching { JSONObject(it) }.getOrNull() } ?: return
        // Uygulama ekrandayken sırayı oda kendi sesiyle duyurur.
        if (MessageBox.foreground.value && notice.optString("kind") in TURNS) return
        Notifications.showRoomNotice(ctx, notice.optString("conversationId"), notice.optString("title"), notice.optString("text"))
    }

    // Kimden ne geldiği sunucudan şifreli indirilip cihazda öğrenilir.
    private suspend fun receiveMessages() {
        val ctx = applicationContext
        val saved = (TokenKeeper.current(ctx) as? ApiResult.Success)?.value
        if (saved == null || !MessageBox.sync(ctx, saved.accessToken, saved.userId)) {
            if (!MessageBox.foreground.value) Notifications.showNewMessage(ctx, "", "Mimir")
            return
        }
        // Uygulama ekrandayken mesaj zaten görünür; bildirim arka plan içindir.
        if (MessageBox.foreground.value) return
        val fresh = MessageBox.takeUnnotified(saved.userId)
        if (fresh.isEmpty()) return
        val api = Apis.messaging(saved.accessToken)
        val names = (api.listConversations() as? ApiResult.Success)
            ?.value?.associate { it.id to it.displayName }.orEmpty()
        api.close()
        // Bildirimde mesaj metni gösterilmez; yalnızca kimden geldiği yazar.
        fresh.map { it.conversationId }.distinct().forEach { conv ->
            Notifications.showNewMessage(ctx, conv, names[conv].orEmpty())
        }
    }

    override fun onNewToken(token: String) {
        scope.launch {
            val saved = (TokenKeeper.current(applicationContext) as? ApiResult.Success)?.value ?: return@launch
            runCatching { Apis.push(saved.accessToken).registerDevice(token) }
                .onFailure { Log.w(TAG, "registerDevice fail", it) }
        }
    }

    private companion object {
        const val TAG = "MimirFcm"
        val TURNS = setOf("focus", "break", "done")
        const val WORK_LIMIT_MS = 18_000L
    }
}
