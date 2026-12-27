package com.aykutcincik.mimir.call.group

import com.aykutcincik.mimir.call.media.retire
import com.aykutcincik.mimir.call.webrtc.utils.createValue
import com.aykutcincik.mimir.call.webrtc.utils.setValue
import com.aykutcincik.mimir.crypto.ffi.Encoding
import com.aykutcincik.mimir.crypto.ffi.LinkState
import com.aykutcincik.mimir.crypto.ffi.SendPlan
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.withTimeoutOrNull
import org.webrtc.AudioTrack
import org.webrtc.DataChannel
import org.webrtc.IceCandidate
import org.webrtc.MediaConstraints
import org.webrtc.MediaStream
import org.webrtc.MediaStreamTrack.MediaType
import org.webrtc.PeerConnection
import org.webrtc.PeerConnectionFactory
import org.webrtc.RTCStatsReport
import org.webrtc.RtpParameters
import org.webrtc.RtpTransceiver
import org.webrtc.RtpTransceiver.RtpTransceiverDirection
import org.webrtc.SessionDescription
import org.webrtc.VideoTrack

/** Bir kişiyle doğrudan bağlantı: 0 ses, 1 kamera, 2 ekran, 3 ekranın sesi. Hatların sırası protokolün parçasıdır. */
class GroupLink(
    private val peers: PeerConnectionFactory,
    private val servers: suspend () -> List<PeerConnection.IceServer>,
    private val microphone: AudioTrack,
    private val camera: () -> VideoTrack?,
    private val screen: () -> VideoTrack?,
    private val onState: (LinkState) -> Unit,
) : MediaLink {
    private var connection: PeerConnection? = null
    private var lines: List<RtpTransceiver> = emptyList()
    private val gathered = CompletableDeferred<Unit>()
    @Volatile private var closed = false

    override var video: LinkVideo? = null
        private set

    override suspend fun offer(): String {
        val pc = open()
        val init = STREAMS.map { RtpTransceiver.RtpTransceiverInit(RtpTransceiverDirection.SEND_RECV, listOf(it)) }
        lines = listOf(
            pc.addTransceiver(microphone, init[AUDIO]),
            pc.addTransceiver(MediaType.MEDIA_TYPE_VIDEO, init[CAMERA]),
            pc.addTransceiver(MediaType.MEDIA_TYPE_VIDEO, init[SCREEN]),
            pc.addTransceiver(MediaType.MEDIA_TYPE_AUDIO, init[SOUND]),
        )
        restrict()
        return publish(pc, createValue { pc.createOffer(it, MediaConstraints()) }.getOrThrow())
    }

    override suspend fun answer(sdp: String): String {
        val pc = open()
        setValue { pc.setRemoteDescription(it, SessionDescription(SessionDescription.Type.OFFER, sdp)) }.getOrThrow()
        alive()
        lines = pc.transceivers.toList()
        val kinds = lines.map { it.mediaType }
        check(kinds == KINDS) { "beklenmeyen hatlar: $kinds" }
        // Yön cevaptan önce verilmezse cevap yalnızca alır; sonradan açılan kamera karşıya gitmezdi.
        lines.forEachIndexed { index, line ->
            check(line.setDirection(RtpTransceiverDirection.SEND_RECV))
            line.sender.setStreams(listOf(STREAMS[index]))
        }
        check(lines[AUDIO].sender.setTrack(microphone, false))
        restrict()
        val answer = createValue { pc.createAnswer(it, MediaConstraints()) }.getOrThrow()
        return publish(pc, answer).also { receive() }
    }

    override suspend fun accept(sdp: String) {
        val pc = alive()
        setValue { pc.setRemoteDescription(it, SessionDescription(SessionDescription.Type.ANSWER, sdp)) }.getOrThrow()
        alive()
        receive()
    }

    override fun send(plan: SendPlan) {
        if (closed || lines.size != KINDS.size) return
        send(CAMERA, camera(), plan.camera, RtpParameters.DegradationPreference.MAINTAIN_FRAMERATE)
        // Paylaşılan ekranda yazı okunabilsin: bant daralınca çözünürlük değil kare hızı düşer.
        send(SCREEN, screen(), plan.screen, RtpParameters.DegradationPreference.MAINTAIN_RESOLUTION)
    }

    override suspend fun level(): Double {
        val pc = connection ?: return 0.0
        if (closed || lines.size != KINDS.size) return 0.0
        return level("inbound-rtp") { pc.getStats(lines[AUDIO].receiver, it) }
    }

    suspend fun ownLevel(): Double {
        val pc = connection ?: return 0.0
        if (closed || lines.size != KINDS.size) return 0.0
        return level("media-source") { pc.getStats(lines[AUDIO].sender, it) }
    }

    override fun close() {
        if (closed) return
        closed = true
        video = null
        val pc = connection ?: return
        connection = null
        pc.close()
        // Görüntüyü çizen ekran kanalı bırakmadan bellekten silinmesin.
        retire { pc.dispose() }
    }

    private suspend fun open(): PeerConnection {
        val config = PeerConnection.RTCConfiguration(servers()).apply {
            sdpSemantics = PeerConnection.SdpSemantics.UNIFIED_PLAN
            bundlePolicy = PeerConnection.BundlePolicy.MAXBUNDLE
            rtcpMuxPolicy = PeerConnection.RtcpMuxPolicy.REQUIRE
            tcpCandidatePolicy = PeerConnection.TcpCandidatePolicy.DISABLED
        }
        check(!closed) { "bağlantı kapandı" }
        return checkNotNull(peers.createPeerConnection(config, Events())).also { connection = it }
    }

    private fun alive(): PeerConnection = checkNotNull(connection.takeIf { !closed }) { "bağlantı kapandı" }

    private fun restrict() {
        val wanted = setOf("vp8", "rtx")
        val codecs = peers.getRtpReceiverCapabilities(MediaType.MEDIA_TYPE_VIDEO).codecs.filter { it.name.lowercase() in wanted }
        val opus = peers.getRtpReceiverCapabilities(MediaType.MEDIA_TYPE_AUDIO).codecs.filter { it.name.equals("opus", ignoreCase = true) }
        lines[AUDIO].setCodecPreferences(opus).throwError()
        lines[CAMERA].setCodecPreferences(codecs).throwError()
        lines[SCREEN].setCodecPreferences(codecs).throwError()
        lines[SOUND].setCodecPreferences(opus).throwError()
    }

    private suspend fun publish(pc: PeerConnection, description: SessionDescription): String {
        alive()
        setValue { pc.setLocalDescription(it, description) }.getOrThrow()
        alive()
        limit(lines[AUDIO]) { it.maxBitrateBps = OPUS_BPS }
        withTimeoutOrNull(GATHER_MS) { gathered.await() }
        return alive().localDescription.description
    }

    private fun receive() {
        video = LinkVideo(lines[CAMERA].receiver.track() as? VideoTrack, lines[SCREEN].receiver.track() as? VideoTrack)
    }

    private fun send(line: Int, track: VideoTrack?, plan: Encoding?, preference: RtpParameters.DegradationPreference) {
        val sender = lines[line].sender
        val wanted = track.takeIf { plan != null }
        if (sender.track() !== wanted) sender.setTrack(wanted, false)
        limit(lines[line], preference) {
            it.active = wanted != null
            if (plan == null) return@limit
            it.scaleResolutionDownBy = plan.scaleDown
            it.maxFramerate = plan.fps
            it.minBitrateBps = plan.minKbps * 1000
            it.maxBitrateBps = plan.maxKbps * 1000
        }
    }

    private fun limit(line: RtpTransceiver, preference: RtpParameters.DegradationPreference? = null, change: (RtpParameters.Encoding) -> Unit) {
        val parameters = line.sender.parameters
        parameters.encodings.forEach(change)
        if (preference != null) parameters.degradationPreference = preference
        line.sender.setParameters(parameters)
    }

    private suspend fun level(type: String, ask: ((RTCStatsReport) -> Unit) -> Unit): Double {
        val report = CompletableDeferred<RTCStatsReport>()
        ask { report.complete(it) }
        val stats = withTimeoutOrNull(STATS_MS) { report.await() } ?: return 0.0
        return stats.statsMap.values.filter { it.type == type }.maxOfOrNull { (it.members["audioLevel"] as? Double) ?: 0.0 } ?: 0.0
    }

    private inner class Events : PeerConnection.Observer {
        override fun onConnectionChange(state: PeerConnection.PeerConnectionState) {
            if (closed) return
            when (state) {
                PeerConnection.PeerConnectionState.CONNECTED -> onState(LinkState.CONNECTED)
                PeerConnection.PeerConnectionState.DISCONNECTED -> onState(LinkState.DISCONNECTED)
                PeerConnection.PeerConnectionState.FAILED -> onState(LinkState.FAILED)
                else -> Unit
            }
        }

        override fun onIceGatheringChange(state: PeerConnection.IceGatheringState) {
            if (state == PeerConnection.IceGatheringState.COMPLETE) gathered.complete(Unit)
        }

        override fun onSignalingChange(state: PeerConnection.SignalingState) = Unit
        override fun onIceConnectionChange(state: PeerConnection.IceConnectionState) = Unit
        override fun onIceConnectionReceivingChange(receiving: Boolean) = Unit
        override fun onIceCandidate(candidate: IceCandidate) = Unit
        override fun onIceCandidatesRemoved(candidates: Array<out IceCandidate>) = Unit
        override fun onAddStream(stream: MediaStream) = Unit
        override fun onRemoveStream(stream: MediaStream) = Unit
        override fun onDataChannel(channel: DataChannel) = Unit
        override fun onRenegotiationNeeded() = Unit
    }

    private companion object {
        const val AUDIO = 0
        const val CAMERA = 1
        const val SCREEN = 2
        const val SOUND = 3
        val KINDS = listOf(MediaType.MEDIA_TYPE_AUDIO, MediaType.MEDIA_TYPE_VIDEO, MediaType.MEDIA_TYPE_VIDEO, MediaType.MEDIA_TYPE_AUDIO)
        // Aynı akıştaki ses, geciken görüntüyü bekler; hat sırasıyla ayrı akışlar sesi serbest bırakır.
        val STREAMS = listOf("voice", "camera", "screen", "sound")
        const val OPUS_BPS = 32_000
        const val GATHER_MS = 2_500L
        const val STATS_MS = 400L
    }
}
