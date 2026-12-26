/*
 * Adapted from GetStream/webrtc-in-jetpack-compose (Apache 2.0)
 * Original: io.getstream.webrtc.sample.compose.webrtc.sessions.WebRtcSessionManagerImpl
 *
 * Mimir farkları:
 *  - Görüntü hattı hep açık; kamera ve ekran aynı hattı sırayla kullanır
 *  - 1-1 peer-bound (room değil)
 *  - State machine (Idle/Outgoing/Incoming/Connecting/Connected/Ended)
 *  - Bizim TURN credentials API'sinden ICE servers fetch
 *  - SignalingCommand'a peerId tracking eklenmiş
 */
package com.aykutcincik.mimir.call.webrtc.session

import android.content.Context
import android.content.Intent
import com.aykutcincik.mimir.call.media.CameraFeed
import com.aykutcincik.mimir.call.media.ScreenFeed
import com.aykutcincik.mimir.call.media.retire
import com.aykutcincik.mimir.call.turnServers
import com.aykutcincik.mimir.call.webrtc.audio.CallAudioManager
import com.aykutcincik.mimir.call.webrtc.peer.StreamPeerConnection
import com.aykutcincik.mimir.call.webrtc.peer.StreamPeerConnectionFactory
import com.aykutcincik.mimir.call.webrtc.peer.StreamPeerType
import com.aykutcincik.mimir.call.webrtc.signaling.SignalingClient
import com.aykutcincik.mimir.call.webrtc.signaling.SignalingCommand
import com.aykutcincik.mimir.call.webrtc.signaling.SignalingEvent
import com.aykutcincik.mimir.call.webrtc.utils.taggedLogger
import com.aykutcincik.mimir.crypto.E2eeException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.webrtc.AudioSource
import org.webrtc.AudioTrack
import org.webrtc.IceCandidate
import org.webrtc.MediaConstraints
import org.webrtc.PeerConnection
import org.webrtc.RtpParameters
import org.webrtc.RtpSender
import org.webrtc.SessionDescription
import org.webrtc.VideoSink
import org.webrtc.VideoSource
import org.webrtc.VideoTrack
import java.util.UUID
import java.util.concurrent.atomic.AtomicLong

private const val ICE_SEPARATOR = '|'
private const val MAX_EARLY_ICE = 64
private const val CONNECT_TIMEOUT_MS = 25_000L
private const val DISCONNECT_GRACE_MS = 10_000L
private const val REMOTE_VIDEO_STALE_MS = 2_000L

/**
 * Tek bir 1-1 sesli arama oturumu. CallManager bunu wrap eder + lifecycle yönetir.
 */
class CallSession(
    private val context: Context,
    private val signalingClient: SignalingClient,
    private val peerConnectionFactory: StreamPeerConnectionFactory,
    private val myUserId: String,
    private val accessToken: String,
    private val audioManager: CallAudioManager,
    /** Bildirimli servisi ekran paylaşımı için öne alır; alınmadan sistem yakalamaya izin vermez. */
    announceScreen: suspend () -> Boolean,
    private val onNotice: (String) -> Unit,
) {

    /** Karşıya giden görüntü. İkisi aynı hattı kullanır; ekran paylaşılırken kamera kapanır. */
    enum class Shown { NOTHING, CAMERA, SCREEN }

    sealed interface State {
        data object Idle : State
        data class Outgoing(val peerId: String, val peerUsername: String) : State
        data class Incoming(val peerId: String, val peerUsername: String, val sdpOffer: String) : State
        data class Connecting(val peerId: String, val peerUsername: String) : State
        data class Connected(val peerId: String, val peerUsername: String, val startedAt: Long) : State
        data class Ended(val reason: String) : State
    }

    private val logger by taggedLogger("Mimir.CallSession")
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    private val _state = MutableStateFlow<State>(State.Idle)
    val state: StateFlow<State> = _state.asStateFlow()

    private val camera = CameraFeed(context, peerConnectionFactory, 1280, 720, 30) {
        show(Shown.NOTHING)
        onNotice("Kamera kapandı: başka bir uygulama kullanıyor olabilir.")
    }
    private val screen = ScreenFeed(context, peerConnectionFactory, announceScreen) { show(Shown.NOTHING) }

    /** Kamera açıkken dolu; önizleme bunu çizer. */
    val localVideo: StateFlow<VideoTrack?> = camera.track
    val frontCamera: StateFlow<Boolean> = camera.front

    private val _shown = MutableStateFlow(Shown.NOTHING)
    val shown: StateFlow<Shown> = _shown.asStateFlow()

    private val _muted = MutableStateFlow(false)
    val muted: StateFlow<Boolean> = _muted.asStateFlow()
    @Volatile private var held = false

    // Karşı tarafın görüntü kanalı; yalnızca kare akarken dolu.
    private val _remoteVideo = MutableStateFlow<VideoTrack?>(null)
    val remoteVideo: StateFlow<VideoTrack?> = _remoteVideo.asStateFlow()

    // Kamera ve ekran kapalıyken hatta duran, hiç kare üretmeyen kanal.
    private var idleSource: VideoSource? = null
    private var idleTrack: VideoTrack? = null
    private var videoSender: RtpSender? = null
    private val showLock = Mutex()
    private val setupLock = Mutex()
    private var setupJob: Job? = null
    private var remoteVideoTrack: VideoTrack? = null
    private var remoteFrameWatch: Job? = null
    private val lastRemoteFrameAt = AtomicLong(0)
    private val remoteFrameSink = VideoSink { lastRemoteFrameAt.set(System.currentTimeMillis()) }

    private var audioSource: AudioSource? = null
    private var localAudioTrack: AudioTrack? = null
    private var peerConnection: StreamPeerConnection? = null
    private var outgoingTimeoutJob: Job? = null
    private var connectTimeoutJob: Job? = null
    private var disconnectGraceJob: Job? = null

    // Karşı tarafın adayları, bizde PeerConnection kurulmadan (telefon çalarken) gelebilir.
    private val iceLock = Any()
    private val earlyRemoteIce = mutableListOf<Pair<String, IceCandidate>>()

    // Arayan, hangi cihazın açacağını cevap gelene kadar bilmez; adaylar o ana dek burada bekler.
    private val localIce = mutableListOf<String>()

    // Görüntü hattı her aramada açılır; kamera kapalıyken üzerinden kare akmaz.
    private val mediaConstraints = MediaConstraints().apply {
        mandatory.add(MediaConstraints.KeyValuePair("OfferToReceiveAudio", "true"))
        mandatory.add(MediaConstraints.KeyValuePair("OfferToReceiveVideo", "true"))
    }

    private val audioConstraints: MediaConstraints by lazy {
        MediaConstraints().apply {
            optional.add(MediaConstraints.KeyValuePair("googEchoCancellation", "true"))
            optional.add(MediaConstraints.KeyValuePair("googAutoGainControl", "true"))
            optional.add(MediaConstraints.KeyValuePair("googHighpassFilter", "true"))
            optional.add(MediaConstraints.KeyValuePair("googNoiseSuppression", "true"))
            optional.add(MediaConstraints.KeyValuePair("DtlsSrtpKeyAgreement", "true"))
        }
    }

    init {
        // Inbound signaling event'leri dinle
        scope.launch {
            signalingClient.incoming.collect { ev -> handleIncomingSignal(ev) }
        }
    }

    // ──────────────────── Public API ────────────────────

    fun startOutgoing(peerId: String, peerUsername: String) {
        if (_state.value !is State.Idle && _state.value !is State.Ended) {
            logger.w { "startOutgoing skip — state=${_state.value::class.simpleName}" }
            return
        }
        resetIceBuffers()
        _state.value = State.Outgoing(peerId, peerUsername)
        setupJob = scope.launch { doOutgoing(peerId) }
    }

    fun acceptIncoming() {
        val incoming = _state.value as? State.Incoming ?: return
        signalingClient.accept(incoming.peerId)
        _state.value = State.Connecting(incoming.peerId, incoming.peerUsername)
        setupJob = scope.launch { doAnswer(incoming.peerId, incoming.sdpOffer) }
    }

    fun rejectIncoming() {
        val incoming = _state.value as? State.Incoming ?: return
        // 1. UI state sync — hemen Ended (network IO beklemeden)
        endSync("Reddedildi")
        // 2. Signaling async — peer'a haber ver
        scope.launch {
            runCatching { signalingClient.send(SignalingCommand.REJECT, incoming.peerId, "") }
        }
    }

    fun hangup() {
        val peerId = currentPeerId() ?: run { endSync("Bitti"); return }
        // 1. UI state sync
        endSync("Bitti")
        // 2. Signaling async
        scope.launch {
            runCatching { signalingClient.send(SignalingCommand.END, peerId, "") }
        }
    }

    fun setMuted(muted: Boolean) {
        _muted.value = muted
        applyMute()
    }

    /** Telefon görüşmesi araya girince ses iki yönde de durur; seçilen sessizlik durumu bozulmaz. */
    fun setHeld(held: Boolean) {
        if (this.held == held) return
        this.held = held
        applyMute()
        if (localAudioTrack != null) peerConnectionFactory.setPlaybackMuted(held)
    }

    private fun applyMute() {
        runCatching { localAudioTrack?.setEnabled(!_muted.value && !held) }
    }

    fun setCameraEnabled(on: Boolean) = show(if (on) Shown.CAMERA else Shown.NOTHING)
    fun switchCamera() = camera.switch()
    fun shareScreen(permission: Intent) = show(Shown.SCREEN, permission)

    fun stopScreen() {
        if (_shown.value == Shown.SCREEN) show(Shown.NOTHING)
    }

    /** Yeniden anlaşma gerekmez: hat baştan kurulu, yalnızca üzerindeki kanal değişir. */
    private fun show(next: Shown, permission: Intent? = null) {
        scope.launch {
            showLock.withLock {
                val pc = peerConnection
                if (next == _shown.value || (pc == null && next != Shown.NOTHING)) return@withLock
                put(null, null)
                camera.stop()
                screen.stop()
                _shown.value = Shown.NOTHING
                if (next == Shown.NOTHING) return@withLock
                val feed = if (next == Shown.CAMERA) camera else screen
                if (next == Shown.SCREEN) screen.permission = permission
                val started = feed.start()
                when {
                    // Açılırken arama bitti: yakalama arkada kalmasın.
                    peerConnection !== pc -> feed.stop()
                    !started -> onNotice(if (next == Shown.CAMERA) "Kamera açılamadı." else "Ekran paylaşımı başlatılamadı.")
                    else -> {
                        put(feed.track.value, if (next == Shown.SCREEN) RtpParameters.DegradationPreference.MAINTAIN_RESOLUTION else null)
                        _shown.value = next
                    }
                }
            }
        }
    }

    private fun put(track: VideoTrack?, preference: RtpParameters.DegradationPreference?) {
        val sender = videoSender ?: return
        runCatching {
            sender.setTrack(track ?: idleTrack, false)
            val parameters = sender.parameters
            parameters.degradationPreference = preference ?: RtpParameters.DegradationPreference.MAINTAIN_FRAMERATE
            sender.setParameters(parameters)
        }.onFailure { logger.e { "görüntü kanalı değişmedi: ${it.message}" } }
    }

    /** FCM üzerinden gelen offer'ı manuel inject (app dead'ken). */
    fun injectIncomingOffer(callerId: String, callerUsername: String, sdpOffer: String) {
        if (_state.value !is State.Idle && _state.value !is State.Ended) {
            // Meşgul — yeni offer'ı sessizce yok say, glare resolver yetersiz şu an
            logger.w { "inject skip — busy" }
            return
        }
        resetIceBuffers()
        _state.value = State.Incoming(callerId, callerUsername, sdpOffer)
    }

    fun dispose() {
        scope.cancel()
        // Kendi kapsamı artık yok; mikrofon ve kamera yine de kapanmalı.
        CoroutineScope(Dispatchers.Default).launch { cleanup() }
    }

    // ──────────────────── Internal flow ────────────────────

    private suspend fun doOutgoing(peerId: String) {
        try {
            val iceServers = turnServers(accessToken)
            val pc = open(iceServers, peerId, StreamPeerType.PUBLISHER)

            val offer = pc.createOffer().getOrThrow()
            pc.setLocalDescription(offer).getOrThrow()
            signalingClient.send(SignalingCommand.OFFER, peerId, offer.description)

            startOutgoingTimeout(peerId)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            logger.e { "outgoing fail: ${e.message}" }
            end(failureText(e))
        }
    }

    private suspend fun doAnswer(peerId: String, sdpOffer: String) {
        try {
            val iceServers = turnServers(accessToken)
            val pc = open(iceServers, peerId, StreamPeerType.SUBSCRIBER)
            startConnectTimeout()

            pc.setRemoteDescription(SessionDescription(SessionDescription.Type.OFFER, sdpOffer)).getOrThrow()
            val answer = pc.createAnswer().getOrThrow()
            pc.setLocalDescription(answer).getOrThrow()
            signalingClient.send(SignalingCommand.ANSWER, peerId, answer.description)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            logger.e { "answer fail: ${e.message}" }
            runCatching { signalingClient.send(SignalingCommand.REJECT, peerId, "") }
            end(failureText(e))
        }
    }

    /** Hazırlık sürerken arama kapatıldıysa mikrofon ve bağlantı hiç açılmaz. */
    private suspend fun open(servers: List<PeerConnection.IceServer>, peerId: String, type: StreamPeerType): StreamPeerConnection =
        setupLock.withLock {
            currentCoroutineContext().ensureActive()
            val pc = createPeer(servers, peerId, type)
            adoptPeer(pc, peerId)
            // Ses odağı ve arama modu, mikrofon kanalı eklenmeden önce alınmalı.
            audioManager.start(this)
            attachLocalAudio(pc)
            attachLocalVideo(pc)
            pc
        }

    private fun failureText(e: Exception): String =
        (e as? E2eeException)?.message ?: "Hata: ${e.message?.take(60) ?: e.javaClass.simpleName}"

    private fun startOutgoingTimeout(peerId: String) {
        outgoingTimeoutJob?.cancel()
        outgoingTimeoutJob = scope.launch {
            delay(30_000L)
            val s = _state.value
            if (s is State.Outgoing && s.peerId == peerId) {
                runCatching { signalingClient.send(SignalingCommand.END, peerId, "") }
                end("Cevap yok")
            }
        }
    }

    private suspend fun handleIncomingSignal(ev: SignalingEvent) {
        when (ev.command) {
            SignalingCommand.OFFER -> handleRemoteOffer(ev.peerId, ev.callerUsername, ev.payload)
            SignalingCommand.ANSWER -> handleRemoteAnswer(ev.peerId, ev.payload)
            SignalingCommand.ICE -> handleRemoteIce(ev.peerId, ev.payload)
            SignalingCommand.REJECT -> {
                val s = _state.value
                if (s is State.Outgoing && s.peerId == ev.peerId) end("Karşı taraf reddetti")
            }
            SignalingCommand.END -> {
                val s = _state.value
                val peerId = currentPeerId()
                if (peerId == ev.peerId) end("Karşı taraf kapattı")
            }
            SignalingCommand.HANDLED -> {
                val s = _state.value
                if (s is State.Incoming && s.peerId == ev.peerId) end("Başka cihazında yanıtlandı")
            }
        }
    }

    private fun handleRemoteOffer(callerId: String, callerUsername: String, sdpOffer: String) {
        // Aynı teklif hem SignalR'dan hem FCM'den gelir; ikinci kopya ret sayılmamalı.
        if (callerId == currentPeerId() && _state.value !is State.Outgoing) {
            logger.i { "duplicate offer ignored" }
            return
        }
        when (val s = _state.value) {
            is State.Idle, is State.Ended -> {
                resetIceBuffers()
                _state.value = State.Incoming(callerId, callerUsername, sdpOffer)
            }
            is State.Outgoing -> {
                // Glare resolution — küçük ID kazanır
                if (callerId < myUserId) {
                    logger.i { "glare: peer wins, accepting incoming" }
                    scope.launch {
                        runCatching { signalingClient.send(SignalingCommand.END, s.peerId, "") }
                        cleanup()
                        resetIceBuffers()
                        _state.value = State.Incoming(callerId, callerUsername, sdpOffer)
                    }
                } else {
                    logger.i { "glare: we win, rejecting peer" }
                    scope.launch { runCatching { signalingClient.send(SignalingCommand.REJECT, callerId, "") } }
                }
            }
            else -> scope.launch { runCatching { signalingClient.send(SignalingCommand.REJECT, callerId, "") } }
        }
    }

    private suspend fun handleRemoteAnswer(answererId: String, sdpAnswer: String) {
        val outgoing = _state.value as? State.Outgoing ?: return
        if (outgoing.peerId != answererId) return
        outgoingTimeoutJob?.cancel()
        _state.value = State.Connecting(outgoing.peerId, outgoing.peerUsername)
        peerConnection?.setRemoteDescription(SessionDescription(SessionDescription.Type.ANSWER, sdpAnswer))
        startConnectTimeout()

        val resend = synchronized(iceLock) { localIce.toList() }
        // Gelen sinyal akışını bekletmemek için ayrı coroutine.
        scope.launch {
            resend.forEach { payload ->
                runCatching { signalingClient.send(SignalingCommand.ICE, answererId, payload) }
            }
        }
    }

    private suspend fun handleRemoteIce(fromUserId: String, candidatePayload: String) {
        val parts = candidatePayload.split(ICE_SEPARATOR)
        if (parts.size != 3) return
        val candidate = IceCandidate(parts[0], parts[1].toIntOrNull() ?: 0, parts[2])
        val pc = synchronized(iceLock) {
            val current = peerConnection
            if (current == null && earlyRemoteIce.size < MAX_EARLY_ICE) {
                earlyRemoteIce.add(fromUserId to candidate)
            }
            current
        }
        pc?.addIceCandidate(candidate)
    }

    /** PeerConnection'ı sahiplen ve o ana kadar biriken adayları ona aktar. */
    private suspend fun adoptPeer(pc: StreamPeerConnection, peerId: String) {
        val early = synchronized(iceLock) {
            peerConnection = pc
            val mine = earlyRemoteIce.filter { it.first == peerId }.map { it.second }
            earlyRemoteIce.clear()
            mine
        }
        // Remote description henüz yoksa StreamPeerConnection kendi kuyruğunda bekletir.
        early.forEach { pc.addIceCandidate(it) }
    }

    private fun resetIceBuffers() = synchronized(iceLock) {
        earlyRemoteIce.clear()
        localIce.clear()
    }

    // ──────────────────── WebRTC plumbing ────────────────────

    private fun createPeer(
        iceServers: List<PeerConnection.IceServer>,
        peerId: String,
        type: StreamPeerType,
    ): StreamPeerConnection {
        val cfg = PeerConnection.RTCConfiguration(iceServers).apply {
            sdpSemantics = PeerConnection.SdpSemantics.UNIFIED_PLAN
            // Wi-Fi'dan mobil ağa geçince yeni yollar da denensin.
            continualGatheringPolicy = PeerConnection.ContinualGatheringPolicy.GATHER_CONTINUALLY
        }
        // Geri çağrı, olayın hangi bağlantıdan geldiğini bilmeli; nesne oluşmadan referans verilemiyor.
        var created: StreamPeerConnection? = null
        return peerConnectionFactory.makePeerConnection(
            configuration = cfg,
            type = type,
            mediaConstraints = mediaConstraints,
            onIceCandidateRequest = { iceCandidate, _ ->
                val payload = "${iceCandidate.sdpMid}$ICE_SEPARATOR${iceCandidate.sdpMLineIndex}$ICE_SEPARATOR${iceCandidate.sdp}"
                synchronized(iceLock) { localIce.add(payload) }
                if (_state.value !is State.Outgoing) {
                    scope.launch { runCatching { signalingClient.send(SignalingCommand.ICE, peerId, payload) } }
                }
            },
            onAudioTrack = { logger.i { "remote audio track attached" } },
            onVideoTrack = { track -> created?.let { watchRemoteVideo(it, track) } },
            onIceConnectionState = { state -> created?.let { onIceStateChanged(it, state) } },
        ).also { created = it }
    }

    private fun attachLocalAudio(pc: StreamPeerConnection) {
        val source = peerConnectionFactory.makeAudioSource(audioConstraints)
        audioSource = source
        val track = peerConnectionFactory.makeAudioTrack(source, "audio${UUID.randomUUID()}")
        localAudioTrack = track
        applyMute()
        pc.connection.addTrack(track, listOf("stream0"))
    }

    private fun attachLocalVideo(pc: StreamPeerConnection) {
        val source = peerConnectionFactory.makeVideoSource()
        idleSource = source
        val track = peerConnectionFactory.makeVideoTrack(source, "video${UUID.randomUUID()}")
        idleTrack = track
        videoSender = pc.connection.addTrack(track, listOf("stream0"))
    }

    // Karşı taraf kamerayı kapatınca son kare donup kalmasın diye görüntü, kare akışına göre gösterilir.
    private fun watchRemoteVideo(source: StreamPeerConnection, track: VideoTrack) {
        if (source !== peerConnection) return
        remoteVideoTrack = track
        lastRemoteFrameAt.set(0)
        runCatching { track.addSink(remoteFrameSink) }
        remoteFrameWatch?.cancel()
        remoteFrameWatch = scope.launch {
            while (true) {
                val fresh = System.currentTimeMillis() - lastRemoteFrameAt.get() < REMOTE_VIDEO_STALE_MS
                _remoteVideo.value = if (fresh) track else null
                delay(500)
            }
        }
    }

    /** "Bağlandı" yalnızca ses yolu gerçekten kurulunca gösterilir; kurulamaz ya da koparsa arama kapanır. */
    private fun onIceStateChanged(source: StreamPeerConnection, state: PeerConnection.IceConnectionState) {
        // Kapatılmış eski bağlantının geç gelen olayları yeni aramayı etkilemesin.
        if (source !== peerConnection) return
        when (state) {
            PeerConnection.IceConnectionState.CONNECTED,
            PeerConnection.IceConnectionState.COMPLETED -> {
                connectTimeoutJob?.cancel()
                disconnectGraceJob?.cancel()
                val (pid, uname) = when (val cur = _state.value) {
                    is State.Connecting -> cur.peerId to cur.peerUsername
                    is State.Outgoing -> cur.peerId to cur.peerUsername
                    else -> return
                }
                _state.value = State.Connected(pid, uname, System.currentTimeMillis())
            }
            PeerConnection.IceConnectionState.FAILED -> failCall(source, "Bağlantı kurulamadı")
            PeerConnection.IceConnectionState.DISCONNECTED -> {
                // Ağ değişiminde ICE kendiliğinden toparlanabilir; kısa bir süre tanı.
                disconnectGraceJob?.cancel()
                disconnectGraceJob = scope.launch {
                    delay(DISCONNECT_GRACE_MS)
                    failCall(source, "Bağlantı koptu")
                }
            }
            else -> Unit
        }
    }

    private fun startConnectTimeout() {
        val pc = peerConnection ?: return
        connectTimeoutJob?.cancel()
        connectTimeoutJob = scope.launch {
            delay(CONNECT_TIMEOUT_MS)
            if (_state.value is State.Connecting) failCall(pc, "Bağlantı kurulamadı")
        }
    }

    private fun failCall(source: StreamPeerConnection, reason: String) {
        if (source !== peerConnection) return
        val peerId = currentPeerId() ?: return
        scope.launch { runCatching { signalingClient.send(SignalingCommand.END, peerId, "") } }
        end(reason)
    }

    /**
     * UI state'i SYNC değiştir, cleanup arkadan async. Hangup butonuna basıldığında
     * UI hemen "kapandı" göstersin — peer'a END signal göndermek için network I/O
     * (hub.invoke.blockingGet) state set'i geciktirmesin.
     */
    private fun endSync(reason: String) {
        // Önce state'i değiştir — UI hemen görür
        _state.value = State.Ended(reason)
        // Sonra cleanup + Idle transition (async)
        scope.launch {
            cleanup()
            delay(2000)
            if (_state.value is State.Ended) _state.value = State.Idle
        }
    }

    /** Async end — handler'lardan çağrılır (zaten coroutine içinde). */
    private fun end(reason: String) {
        scope.launch {
            cleanup()
            _state.value = State.Ended(reason)
            delay(2000)
            if (_state.value is State.Ended) _state.value = State.Idle
        }
    }

    private suspend fun cleanup() {
        setupJob?.cancel()
        setupJob = null
        setupLock.withLock { closeAudio() }.let { closeVideo(it) }
    }

    /** Ses ve bağlantı hemen kapanır; dönen iş, artık çizilmeyen nesneleri sonra siler. */
    private fun closeAudio(): () -> Unit {
        outgoingTimeoutJob?.cancel()
        outgoingTimeoutJob = null
        connectTimeoutJob?.cancel()
        connectTimeoutJob = null
        disconnectGraceJob?.cancel()
        disconnectGraceJob = null
        remoteFrameWatch?.cancel()
        remoteFrameWatch = null
        // Arayüz çizmeyi bıraksın diye akış, kanal serbest bırakılmadan önce boşaltılır.
        _remoteVideo.value = null
        runCatching { remoteVideoTrack?.removeSink(remoteFrameSink) }
        remoteVideoTrack = null
        val pc = synchronized(iceLock) { peerConnection.also { peerConnection = null } }
        val microphone = localAudioTrack
        val source = audioSource
        localAudioTrack = null
        audioSource = null
        runCatching { microphone?.setEnabled(false) }
        runCatching { pc?.close() }
        audioManager.stop(this)
        if (microphone != null) peerConnectionFactory.setPlaybackMuted(false)
        held = false
        _muted.value = false
        return {
            pc?.connection?.dispose()
            microphone?.dispose()
            source?.dispose()
        }
    }

    private suspend fun closeVideo(rest: () -> Unit) {
        showLock.withLock {
            camera.stop()
            screen.stop()
            _shown.value = Shown.NOTHING
            videoSender = null
            val idle = idleTrack
            val idleInput = idleSource
            idleTrack = null
            idleSource = null
            retire {
                rest()
                idle?.dispose()
                idleInput?.dispose()
            }
        }
    }

    private fun currentPeerId(): String? = when (val s = _state.value) {
        is State.Outgoing -> s.peerId
        is State.Incoming -> s.peerId
        is State.Connecting -> s.peerId
        is State.Connected -> s.peerId
        else -> null
    }
}
