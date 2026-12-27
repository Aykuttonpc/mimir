package com.aykutcincik.mimir.call.group

import com.aykutcincik.mimir.call.media.VideoFeed
import com.aykutcincik.mimir.call.media.retire
import com.aykutcincik.mimir.call.webrtc.peer.StreamPeerConnectionFactory
import com.aykutcincik.mimir.crypto.ffi.LinkState
import com.aykutcincik.mimir.crypto.ffi.Source
import org.webrtc.MediaConstraints
import org.webrtc.PeerConnection
import java.util.UUID

/** Grup aramasının mikrofonu, görüntü kaynakları ve bağlantıları. */
class PeerMedia(
    private val factory: StreamPeerConnectionFactory,
    private val servers: suspend () -> List<PeerConnection.IceServer>,
    private val camera: VideoFeed,
    private val screen: VideoFeed,
) : GroupMedia {
    private val source = factory.makeAudioSource(
        MediaConstraints().apply {
            for (name in listOf("googEchoCancellation", "googAutoGainControl", "googHighpassFilter", "googNoiseSuppression")) {
                optional.add(MediaConstraints.KeyValuePair(name, "true"))
            }
        },
    )
    private val microphone = factory.makeAudioTrack(source, "ses${UUID.randomUUID()}")
    private val links = ArrayList<GroupLink>()

    override fun link(onState: (LinkState) -> Unit): MediaLink {
        val link = GroupLink(factory.peers, servers, microphone, { camera.track.value }, { screen.track.value }, onState)
        links += link
        return object : MediaLink by link {
            override fun close() {
                links -= link
                link.close()
            }
        }
    }

    override suspend fun start(source: Source) = feed(source).start()
    override fun stop(source: Source) = feed(source).stop()
    override fun setMuted(muted: Boolean) { microphone.setEnabled(!muted) }
    override fun setDeaf(deaf: Boolean) = factory.setPlaybackMuted(deaf)
    override suspend fun ownLevel(): Double = links.firstOrNull()?.ownLevel() ?: 0.0

    override fun close() {
        camera.stop()
        screen.stop()
        links.toList().forEach { it.close() }
        links.clear()
        factory.setPlaybackMuted(false)
        retire {
            microphone.dispose()
            source.dispose()
        }
    }

    private fun feed(source: Source) = if (source == Source.CAMERA) camera else screen
}
