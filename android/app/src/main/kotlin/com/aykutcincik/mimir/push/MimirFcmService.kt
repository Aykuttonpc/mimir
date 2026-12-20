package com.aykutcincik.mimir.push

import android.util.Log
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.crypto.MessageBox
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.DataStoreTokenStorage
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

// Push içerik taşımaz; gelen işaret üzerine bekleyen mesajlar indirilir ve bildirim cihazda üretilir.
class MimirFcmService : FirebaseMessagingService() {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun onMessageReceived(message: RemoteMessage) {
        val data = message.data
        val type = data["type"] ?: return

        if (type == "callOffer") {
            val callerUserId = data["callerUserId"] ?: return
            val callerUsername = data["callerUsername"] ?: ""
            val sdpOffer = data["sdpOffer"] ?: ""

            // FCM offer'ı CallManager'a enjekte — bind() öncesi geldiyse pending'de durur,
            // AuthedScaffold mount edince consumePendingFcmOffer() ile session'a aktarılır.
            if (sdpOffer.isNotBlank()) {
                com.aykutcincik.mimir.call.CallManager.injectIncomingOffer(
                    callerUserId, callerUsername, sdpOffer
                )
            }

            val callState = com.aykutcincik.mimir.call.CallManager.state.value
            val busy = callState is com.aykutcincik.mimir.call.webrtc.session.CallSession.State.Incoming ||
                    callState is com.aykutcincik.mimir.call.webrtc.session.CallSession.State.Connecting ||
                    callState is com.aykutcincik.mimir.call.webrtc.session.CallSession.State.Connected
            if (!busy || sdpOffer.isBlank()) {
                Notifications.showIncomingCall(applicationContext, callerUserId, callerUsername)
            }
            return
        }

        if (type != "newMessage") return

        // Push yalnızca "uyan" der; kimden ne geldiği sunucudan şifreli indirilip cihazda öğrenilir.
        scope.launch {
            val ctx = applicationContext
            val saved = DataStoreTokenStorage(ctx).load() ?: return@launch
            val synced = runCatching { MessageBox.sync(ctx, saved.accessToken, saved.userId) }.getOrDefault(false)
            if (!synced) {
                Notifications.showNewMessage(ctx, "", "Mimir")
                return@launch
            }
            // Uygulama ekrandayken mesaj zaten görünür; bildirim arka plan içindir.
            if (MessageBox.foreground.value) return@launch
            val fresh = MessageBox.takeUnnotified(saved.userId)
            if (fresh.isEmpty()) return@launch
            val api = Apis.messaging(saved.accessToken)
            val names = (runCatching { api.listConversations() }.getOrNull() as? ApiResult.Success)
                ?.value?.associate { it.id to it.displayName }.orEmpty()
            api.close()
            // Bildirimde mesaj metni gösterilmez; yalnızca kimden geldiği yazar.
            fresh.map { it.conversationId }.distinct().forEach { conv ->
                Notifications.showNewMessage(ctx, conv, names[conv].orEmpty())
            }
        }
    }

    override fun onNewToken(token: String) {
        scope.launch {
            val storage = DataStoreTokenStorage(applicationContext)
            val saved = storage.load() ?: return@launch
            runCatching {
                Apis.push(saved.accessToken).registerDevice(token)
            }.onFailure {
                Log.w("MimirFcm", "registerDevice fail", it)
            }
        }
    }
}
