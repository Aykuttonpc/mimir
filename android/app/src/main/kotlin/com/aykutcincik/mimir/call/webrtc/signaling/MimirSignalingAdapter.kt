package com.aykutcincik.mimir.call.webrtc.signaling

import com.aykutcincik.mimir.call.CallCrypto
import com.aykutcincik.mimir.call.webrtc.utils.taggedLogger
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.realtime.RealtimeClient
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.launch
import kotlin.coroutines.EmptyCoroutineContext

/**
 * SignalR hub'ını arama oturumuna bağlar. Teklif, cevap ve adresler burada şifrelenir ve açılır;
 * oturum yalnızca açık içerik görür, hub yalnızca zarf taşır.
 */
class MimirSignalingAdapter(
    private val realtime: RealtimeClient,
) : SignalingClient {

    private val logger by taggedLogger("Mimir.Signaling")
    private val scope = CoroutineScope(SupervisorJob() + EmptyCoroutineContext)

    private val _incoming = MutableSharedFlow<SignalingEvent>(replay = 0, extraBufferCapacity = 16)
    override val incoming: SharedFlow<SignalingEvent> = _incoming.asSharedFlow()

    private var collectJob: Job? = null

    init {
        start()
    }

    private fun start() {
        collectJob?.cancel()
        collectJob = scope.launch {
            realtime.events.collect { ev ->
                when (ev) {
                    is RealtimeClient.RealtimeEvent.IncomingCall -> with(ev.event) {
                        opened { CallCrypto.openOffer(callerId, sdpOffer) }
                            ?.let { emit(SignalingCommand.OFFER, callerId, it, callerUsername) }
                    }
                    is RealtimeClient.RealtimeEvent.CallAnswered -> with(ev.event) {
                        opened { CallCrypto.openAnswer(answererId, sdpAnswer) }
                            ?.let { emit(SignalingCommand.ANSWER, answererId, it) }
                    }
                    is RealtimeClient.RealtimeEvent.IceCandidate -> with(ev.event) {
                        opened { CallCrypto.openIce(fromUserId, candidate) }
                            ?.let { emit(SignalingCommand.ICE, fromUserId, it) }
                    }
                    is RealtimeClient.RealtimeEvent.CallHandled ->
                        emit(SignalingCommand.HANDLED, ev.event.peerUserId, "")
                    is RealtimeClient.RealtimeEvent.CallRejected ->
                        emit(SignalingCommand.REJECT, ev.event.fromUserId, "")
                    is RealtimeClient.RealtimeEvent.CallEnded ->
                        emit(SignalingCommand.END, ev.event.fromUserId, "")
                    else -> {}
                }
            }
        }
    }

    // Açılamayan sinyal yok sayılır; şifresize düşülmez.
    private suspend fun opened(block: suspend () -> String?): String? = try {
        block()
    } catch (e: E2eeException) {
        logger.w { "sinyal açılamadı: ${e.message}" }
        null
    }

    override fun accept(peerId: String) = CallCrypto.accept(peerId)

    private suspend fun emit(command: SignalingCommand, peerId: String, payload: String, callerUsername: String = "") {
        _incoming.emit(SignalingEvent(command, peerId, payload, callerUsername))
        logger.d { "← $command from=$peerId (len=${payload.length})" }
    }

    override suspend fun send(command: SignalingCommand, peerId: String, payload: String) {
        logger.d { "→ $command to=$peerId (len=${payload.length})" }
        when (command) {
            SignalingCommand.OFFER -> realtime.offerCall(peerId, CallCrypto.sealOffer(peerId, payload))
            SignalingCommand.ANSWER -> realtime.answerCall(peerId, CallCrypto.sealAnswer(peerId, payload))
            SignalingCommand.ICE -> realtime.sendIceCandidate(peerId, CallCrypto.sealIce(peerId, payload))
            SignalingCommand.REJECT -> realtime.rejectCall(peerId)
            SignalingCommand.END -> realtime.endCall(peerId)
            SignalingCommand.HANDLED -> Unit
        }
    }

    override val isConnected: Boolean
        get() = realtime.isConnected

    override fun dispose() {
        collectJob?.cancel()
        scope.cancel()
    }
}
