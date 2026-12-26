package com.aykutcincik.mimir.call

import com.aykutcincik.mimir.call.media.VideoFeed
import com.aykutcincik.mimir.call.media.retire
import com.aykutcincik.mimir.call.webrtc.peer.StreamPeerConnectionFactory
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.webrtc.JavaI420Buffer
import org.webrtc.VideoFrame
import org.webrtc.VideoSink
import org.webrtc.VideoTrack
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread

/** Kamera ya da ekran yerine geçen, düz parlaklıkta görüntü. */
class SahteGoruntu(
    private val motor: StreamPeerConnectionFactory,
    private val en: Int,
    private val boy: Int,
    private val parlaklik: Int,
) : VideoFeed {
    private val kanal = MutableStateFlow<VideoTrack?>(null)
    override val track: StateFlow<VideoTrack?> = kanal
    @Volatile private var acik = false
    private var dongu: Thread? = null

    override suspend fun start(): Boolean {
        if (acik) return true
        val kaynak = motor.makeVideoSource(screencast = en > 1000)
        acik = true
        dongu = thread(name = "sahte-goruntu") {
            var sira = 0
            while (acik) {
                val kare = VideoFrame(resim(sira++), 0, System.nanoTime())
                kaynak.capturerObserver.onFrameCaptured(kare)
                kare.release()
                Thread.sleep(66)
            }
        }
        kanal.value = motor.makeVideoTrack(kaynak, "sahte${System.nanoTime()}")
        return true
    }

    override fun stop() {
        acik = false
        dongu?.join(1_000)
        dongu = null
        val eski = kanal.value ?: return
        kanal.value = null
        retire { eski.dispose() }
    }

    // Kenardaki ince şerit her karede değişir; hareketsiz görüntü kodlayıcıda atlanabilir.
    private fun resim(sira: Int): JavaI420Buffer {
        val resim = JavaI420Buffer.allocate(en, boy)
        val satir = ByteArray(resim.strideY) { parlaklik.toByte() }
        for (y in 0 until boy) {
            resim.dataY.apply { position(y * resim.strideY) }.put(satir)
        }
        val serit = ByteArray(resim.strideY) { (40 + (sira * 13 + it) % 160).toByte() }
        for (y in 0 until 8) resim.dataY.apply { position(y * resim.strideY) }.put(serit)
        gri(resim.dataU)
        gri(resim.dataV)
        return resim
    }

    private fun gri(renk: ByteBuffer) = renk.put(ByteArray(renk.remaining()) { 128.toByte() })
}

/** Gelen kareleri sayar, son karenin boyunu ve ortasındaki parlaklığı tutar. */
class Izleyici : VideoSink {
    val kare = AtomicInteger()
    @Volatile var en = 0
    @Volatile var boy = 0
    @Volatile var parlaklik = -1

    override fun onFrame(gelen: VideoFrame) {
        val resim = gelen.buffer.toI420() ?: return
        en = gelen.rotatedWidth
        boy = gelen.rotatedHeight
        parlaklik = resim.dataY.get(resim.strideY * (resim.height / 2) + resim.width / 2).toInt() and 0xff
        resim.release()
        kare.incrementAndGet()
    }
}
