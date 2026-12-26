package com.aykutcincik.mimir.call.media

import android.content.Context
import android.content.Intent
import android.graphics.Point
import android.hardware.display.DisplayManager
import android.media.projection.MediaProjection
import android.os.Handler
import android.os.Looper
import android.view.Display
import com.aykutcincik.mimir.call.webrtc.peer.StreamPeerConnectionFactory
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.webrtc.ScreenCapturerAndroid
import org.webrtc.SurfaceTextureHelper
import org.webrtc.VideoSource
import org.webrtc.VideoTrack
import java.util.UUID

/** Telefonun ekranı. Her paylaşım için sistemin izin penceresi yeniden sorulur. */
class ScreenFeed(
    private val context: Context,
    private val factory: StreamPeerConnectionFactory,
    /** Bildirimli servis "ekran paylaşımı" türüyle öne geçmeden sistem yakalamaya izin vermez. */
    private val announce: suspend () -> Boolean,
    /** Kullanıcı paylaşımı sistemin kendi düğmesinden durdurdu. */
    private val onLost: () -> Unit,
) : VideoFeed {
    private val _track = MutableStateFlow<VideoTrack?>(null)
    override val track: StateFlow<VideoTrack?> = _track

    /** Sistem penceresinin verdiği tek kullanımlık izin. */
    @Volatile var permission: Intent? = null

    private val displays = context.getSystemService(Context.DISPLAY_SERVICE) as DisplayManager
    private var source: VideoSource? = null
    private var capturer: ScreenCapturerAndroid? = null
    private var helper: SurfaceTextureHelper? = null
    private var size = 0 to 0

    // Yalnızca tek uygulama paylaşılıyorsa boyutu ekran değil, sistem bildirir.
    @Volatile private var single = false

    private val callback = object : MediaProjection.Callback() {
        override fun onStop() = onLost()
        override fun onCapturedContentResize(width: Int, height: Int) {
            single = true
            resize(width, height)
        }
    }

    private val rotation = object : DisplayManager.DisplayListener {
        override fun onDisplayAdded(id: Int) = Unit
        override fun onDisplayRemoved(id: Int) = Unit
        override fun onDisplayChanged(id: Int) {
            if (id == Display.DEFAULT_DISPLAY && !single) screen().let { resize(it.x, it.y) }
        }
    }

    // Hareketsiz ekran kare üretmez; sonradan katılan boş görüntü görürdü.
    private val repeat = object : Runnable {
        override fun run() {
            val texture = helper ?: return
            texture.forceFrame()
            texture.handler.postDelayed(this, REPEAT_MS)
        }
    }

    override suspend fun start(): Boolean {
        if (_track.value != null) return true
        val allowed = permission ?: return false
        permission = null
        if (!announce()) return false
        return try {
            single = false
            val input = factory.makeVideoSource(screencast = true).also { source = it }
            val texture = SurfaceTextureHelper.create("MimirEkran", factory.eglBaseContext).also { helper = it }
            val real = screen()
            size = fitWithin(real.x, real.y, LONGEST)
            input.adaptOutputFormat(size.first, size.second, FPS)
            // Başlatma hata verirse stop() bunu da kapatabilsin.
            val display = ScreenCapturerAndroid(allowed, callback).also { capturer = it }
            display.initialize(texture, context, input.capturerObserver)
            display.startCapture(size.first, size.second, FPS)
            displays.registerDisplayListener(rotation, Handler(Looper.getMainLooper()))
            texture.handler.postDelayed(repeat, REPEAT_MS)
            _track.value = factory.makeVideoTrack(input, "ekran${UUID.randomUUID()}")
            true
        } catch (e: Exception) {
            stop()
            false
        }
    }

    override fun stop() {
        permission = null
        val old = _track.value
        _track.value = null
        displays.unregisterDisplayListener(rotation)
        helper?.handler?.removeCallbacks(repeat)
        synchronized(this) {
            runCatching { capturer?.stopCapture() }
            runCatching { capturer?.dispose() }
            capturer = null
        }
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

    @Suppress("DEPRECATION") // Yeni karşılığı uygulama bağlamında pencere ister.
    private fun screen() = Point().also { displays.getDisplay(Display.DEFAULT_DISPLAY).getRealSize(it) }

    private fun resize(width: Int, height: Int) = synchronized(this) {
        val next = fitWithin(width, height, LONGEST)
        val running = capturer
        if (next == size || running == null) return@synchronized
        size = next
        source?.adaptOutputFormat(next.first, next.second, FPS)
        runCatching { running.changeCaptureFormat(next.first, next.second, FPS) }
    }

    private companion object {
        const val LONGEST = 1280
        const val FPS = 10
        const val REPEAT_MS = 500L
    }
}
