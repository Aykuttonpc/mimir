package com.aykutcincik.mimir.call

import android.content.Context
import com.aykutcincik.mimir.call.webrtc.peer.StreamPeerConnectionFactory
import com.aykutcincik.mimir.call.webrtc.session.CallSession
import com.aykutcincik.mimir.call.webrtc.signaling.MimirSignalingAdapter
import com.aykutcincik.mimir.push.Notifications
import com.aykutcincik.mimir.realtime.RealtimeClient
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import org.webrtc.EglBase
import org.webrtc.VideoTrack

/**
 * Mimir call katmanının uygulama-seviyesi tek girişi.
 *
 * Hayat çevrimi:
 *  - `bind(ctx, realtime, userId, accessToken)` — AuthedScaffold mount'ta çağrılır
 *  - `startOutgoing(peerId, peerUsername)` — Chat ekranı "Ara" butonu
 *  - `acceptIncoming() / rejectIncoming() / hangup()` — CallScreen butonları
 *  - `injectIncomingOffer(callerId, username, sdp)` — push ile uyanınca indirilen teklif
 *  - `unbind()` — logout / force-update
 *
 * State flow `CallSession.State` (Idle/Outgoing/Incoming/Connecting/Connected/Ended).
 *
 * Tüm WebRTC complexity GetStream-derived `CallSession`'da. Bu sadece facade.
 */
object CallManager {

    private val _state = MutableStateFlow<CallSession.State>(CallSession.State.Idle)
    val state: StateFlow<CallSession.State> = _state.asStateFlow()

    private val _localVideo = MutableStateFlow<VideoTrack?>(null)
    val localVideo: StateFlow<VideoTrack?> = _localVideo.asStateFlow()
    private val _remoteVideo = MutableStateFlow<VideoTrack?>(null)
    val remoteVideo: StateFlow<VideoTrack?> = _remoteVideo.asStateFlow()

    val eglContext: EglBase.Context? get() = factory?.eglBaseContext

    private var factory: StreamPeerConnectionFactory? = null
    private var signaling: MimirSignalingAdapter? = null
    private var session: CallSession? = null
    private var observerJob: Job? = null
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    fun bind(ctx: Context, realtime: RealtimeClient, myUserId: String, accessToken: String) {
        if (factory == null) {
            factory = StreamPeerConnectionFactory(ctx.applicationContext)
        }
        signaling?.dispose()
        signaling = MimirSignalingAdapter(realtime)

        val s = CallSession(
            context = ctx.applicationContext,
            signalingClient = signaling!!,
            peerConnectionFactory = factory!!,
            myUserId = myUserId,
            accessToken = accessToken,
        )
        session = s

        observerJob?.cancel()
        observerJob = scope.launch {
            launch { s.localVideo.collect { _localVideo.value = it } }
            launch { s.remoteVideo.collect { _remoteVideo.value = it } }
            var ringing: String? = null
            s.state.collect { state ->
                _state.value = state
                val caller = (state as? CallSession.State.Incoming)?.peerId
                // Arama açıldı, reddedildi ya da arayan vazgeçti: bildirim ekranda kalmasın.
                ringing?.takeIf { it != caller }?.let { Notifications.cancelIncomingCall(ctx.applicationContext, it) }
                ringing = caller
            }
        }
    }

    fun unbind() {
        observerJob?.cancel()
        observerJob = null
        session?.dispose()
        session = null
        signaling?.dispose()
        signaling = null
        _state.value = CallSession.State.Idle
        _localVideo.value = null
        _remoteVideo.value = null
    }

    fun startOutgoing(peerId: String, peerUsername: String) =
        session?.startOutgoing(peerId, peerUsername)

    fun acceptIncoming() = session?.acceptIncoming()
    fun rejectIncoming() = session?.rejectIncoming()
    fun hangup() = session?.hangup()
    fun setMuted(muted: Boolean) = session?.setMuted(muted)
    fun setCameraEnabled(on: Boolean) = session?.setCameraEnabled(on)
    fun switchCamera() = session?.switchCamera()
    fun setSpeakerphone(on: Boolean) = session?.setSpeakerphone(on)
    val isSpeakerphoneOn: Boolean get() = session?.isSpeakerphoneOn ?: false

    /** Push ile uyanınca indirilip çözülen teklif; ekran henüz kurulmadıysa bind sonrasına saklanır. */
    fun injectIncomingOffer(callerId: String, callerUsername: String, sdpOffer: String) {
        val current = session
        if (current != null) current.injectIncomingOffer(callerId, callerUsername, sdpOffer)
        else pendingOffer = PendingOffer(callerId, callerUsername, sdpOffer, System.currentTimeMillis())
    }

    private class PendingOffer(val callerId: String, val callerUsername: String, val sdp: String, val at: Long)
    @Volatile private var pendingOffer: PendingOffer? = null

    /** Bind sonrası çağrılır. Arayan 30 sn'de vazgeçer; eski teklif çaldırılmaz. */
    fun consumePendingFcmOffer() {
        val pending = pendingOffer ?: return
        pendingOffer = null
        if (System.currentTimeMillis() - pending.at > 45_000L) return
        session?.injectIncomingOffer(pending.callerId, pending.callerUsername, pending.sdp)
    }
}
