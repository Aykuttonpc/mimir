package com.aykutcincik.mimir.ui.call

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.SurfaceTexture
import android.view.TextureView
import org.webrtc.EglBase
import org.webrtc.EglRenderer
import org.webrtc.GlRectDrawer
import org.webrtc.VideoFrame
import org.webrtc.VideoSink
import org.webrtc.VideoTrack
import java.util.concurrent.CountDownLatch

/**
 * Bir görüntü kanalını çizer. SurfaceView değil TextureView: karolar yuvarlatılır, üst üste biner ve
 * ekran paylaşımı büyütülüp kaydırılır.
 */
@SuppressLint("ViewConstructor")
class VideoTexture(context: Context, egl: EglBase.Context) : TextureView(context), TextureView.SurfaceTextureListener {
    private val renderer = EglRenderer("Mimir")
    @Volatile private var frameWidth = 0
    @Volatile private var frameHeight = 0
    private var released = false

    /** Karenin boyu değişince ana iş parçacığında çağrılır. */
    var onFrameSize: (width: Int, height: Int) -> Unit = { _, _ -> }

    /** Büyütülecek görüntü kendi çözünürlüğünde çizilir; yoksa yakınlaşınca yazılar bulanık kalır. */
    var detailed = false

    private val sink = VideoSink { frame: VideoFrame ->
        renderer.onFrame(frame)
        val width = frame.rotatedWidth
        val height = frame.rotatedHeight
        if (width != frameWidth || height != frameHeight) {
            frameWidth = width
            frameHeight = height
            post {
                if (released) return@post
                resize()
                onFrameSize(width, height)
            }
        }
    }

    init {
        // İlk kare gelene kadar arkadaki ad ve resim görünsün.
        isOpaque = false
        renderer.init(egl, EglBase.CONFIG_RGBA, GlRectDrawer())
        surfaceTextureListener = this
    }

    var track: VideoTrack? = null
        set(value) {
            if (field === value) return
            // Kanal bizden önce serbest bırakılmış olabilir.
            field?.let { runCatching { it.removeSink(sink) } }
            if (field != null) renderer.clearImage()
            // Yeni kanal aynı boyda gelse de boyu yeniden bildirilsin.
            frameWidth = 0
            frameHeight = 0
            field = value
            value?.let { runCatching { it.addSink(sink) } }
        }

    fun setMirror(mirror: Boolean) = renderer.setMirror(mirror)

    fun release() {
        track = null
        released = true
        renderer.release()
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        if (bottom > top) renderer.setLayoutAspectRatio((right - left).toFloat() / (bottom - top))
    }

    private fun resize() {
        val surface = surfaceTexture ?: return
        if (detailed && frameWidth > width) surface.setDefaultBufferSize(frameWidth, frameHeight)
    }

    override fun onSurfaceTextureAvailable(surface: SurfaceTexture, width: Int, height: Int) {
        renderer.createEglSurface(surface)
        resize()
    }

    override fun onSurfaceTextureSizeChanged(surface: SurfaceTexture, width: Int, height: Int) = resize()

    override fun onSurfaceTextureDestroyed(surface: SurfaceTexture): Boolean {
        // Çizim sürerken yüzey silinirse uygulama çöker; son karenin bitmesi beklenir.
        val done = CountDownLatch(1)
        renderer.releaseEglSurface { done.countDown() }
        done.await()
        return true
    }

    override fun onSurfaceTextureUpdated(surface: SurfaceTexture) = Unit
}
