package com.aykutcincik.mimir.call.media

import android.os.Handler
import android.os.Looper
import kotlinx.coroutines.flow.StateFlow
import org.webrtc.VideoTrack

/** Gönderilecek görüntünün kaynağı: kamera ya da ekran. */
interface VideoFeed {
    /** Yakalama sürerken dolu; önizleme de bunu çizer. */
    val track: StateFlow<VideoTrack?>
    suspend fun start(): Boolean
    fun stop()
}

private val main by lazy { Handler(Looper.getMainLooper()) }

/**
 * Ekranda çizilmiş olabilecek yerel (native) nesneleri serbest bırakır. Çizen taraf ana iş
 * parçacığında çalışır; hemen ve başka yerden silmek uygulamayı çökertebilirdi.
 */
fun retire(work: () -> Unit) {
    main.postDelayed({ runCatching(work) }, 1_000)
}

/** Yakalanan görüntünün uzun kenarını sınırlar; kodlayıcı çift sayı ister. */
fun fitWithin(width: Int, height: Int, longest: Int): Pair<Int, Int> {
    if (width <= 0 || height <= 0) return longest to longest
    val scale = minOf(1.0, longest.toDouble() / maxOf(width, height))
    fun even(value: Int) = ((value * scale).toInt() / 2 * 2).coerceAtLeast(2)
    return even(width) to even(height)
}
