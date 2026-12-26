package com.aykutcincik.mimir.call.media

import android.content.Context
import com.aykutcincik.mimir.call.webrtc.peer.StreamPeerConnectionFactory
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.webrtc.Camera2Enumerator
import org.webrtc.CameraVideoCapturer
import org.webrtc.SurfaceTextureHelper
import org.webrtc.VideoSource
import org.webrtc.VideoTrack
import java.util.UUID

class CameraFeed(
    private val context: Context,
    private val factory: StreamPeerConnectionFactory,
    private val width: Int,
    private val height: Int,
    private val fps: Int,
    /** Kamera kullanıcı kapatmadan durdu: başka uygulama aldı ya da hata verdi. */
    private val onLost: () -> Unit,
) : VideoFeed {
    private val _track = MutableStateFlow<VideoTrack?>(null)
    override val track: StateFlow<VideoTrack?> = _track

    private val _front = MutableStateFlow(true)
    val front: StateFlow<Boolean> = _front

    private var source: VideoSource? = null
    private var capturer: CameraVideoCapturer? = null
    private var helper: SurfaceTextureHelper? = null

    private inner class Events : CameraVideoCapturer.CameraEventsHandler {
        override fun onCameraError(error: String?) = onLost()
        override fun onCameraDisconnected() = onLost()
        override fun onCameraFreezed(error: String?) = onLost()
        override fun onCameraOpening(name: String?) = Unit
        override fun onFirstFrameAvailable() = Unit
        override fun onCameraClosed() = Unit
    }

    override suspend fun start(): Boolean {
        if (_track.value != null) return true
        val enumerator = Camera2Enumerator(context)
        val names = enumerator.deviceNames
        val name = names.firstOrNull { enumerator.isFrontFacing(it) } ?: names.firstOrNull() ?: return false
        _front.value = enumerator.isFrontFacing(name)
        return try {
            val input = factory.makeVideoSource().also { source = it }
            // Kamera istenen boyu veremezse yakını gelir; fazlası kırpılır.
            input.adaptOutputFormat(width, height, fps)
            val texture = SurfaceTextureHelper.create("MimirKamera", factory.eglBaseContext).also { helper = it }
            // Başlatma hata verirse stop() bunu da kapatabilsin.
            val camera = enumerator.createCapturer(name, Events()).also { capturer = it }
            camera.initialize(texture, context, input.capturerObserver)
            camera.startCapture(width, height, fps)
            _track.value = factory.makeVideoTrack(input, "kamera${UUID.randomUUID()}")
            true
        } catch (e: Exception) {
            stop()
            false
        }
    }

    fun switch() {
        capturer?.switchCamera(object : CameraVideoCapturer.CameraSwitchHandler {
            override fun onCameraSwitchDone(front: Boolean) { _front.value = front }
            override fun onCameraSwitchError(error: String?) = Unit
        })
    }

    override fun stop() {
        val old = _track.value
        _track.value = null
        runCatching { capturer?.stopCapture() }
        runCatching { capturer?.dispose() }
        capturer = null
        val texture = helper
        val input = source
        helper = null
        source = null
        retire {
            old?.dispose()
            input?.dispose()
            texture?.dispose()
        }
    }
}
