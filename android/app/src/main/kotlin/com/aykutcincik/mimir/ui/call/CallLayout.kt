package com.aykutcincik.mimir.ui.call

import kotlin.math.max
import kotlin.math.min

/** Izgaranın sütun sayısı: [count] kişilik karolar [width]×[height] alanda en büyük nasıl durur. */
fun columnsFor(count: Int, width: Float, height: Float): Int {
    if (count <= 1 || width <= 0f || height <= 0f) return 1
    return (1..count).maxBy { columns ->
        val rows = (count + columns - 1) / columns
        min(width / columns, height / rows)
    }
}

/** Görüntünün en az bu kadarı görünecekse kutu doldurulur; daha azında kırpılmaz, kenarlar boş kalır. */
private const val ENOUGH = 0.7f

fun fills(frameWidth: Int, frameHeight: Int, boxWidth: Float, boxHeight: Float): Boolean {
    if (frameWidth <= 0 || frameHeight <= 0 || boxWidth <= 0f || boxHeight <= 0f) return true
    val frame = frameWidth.toFloat() / frameHeight
    val box = boxWidth / boxHeight
    return min(frame / box, box / frame) >= ENOUGH
}

/** Kırpmadan sığan en büyük boy. */
fun fitInside(frameWidth: Int, frameHeight: Int, boxWidth: Float, boxHeight: Float): Pair<Float, Float> {
    if (frameWidth <= 0 || frameHeight <= 0) return boxWidth to boxHeight
    val scale = min(boxWidth / frameWidth, boxHeight / frameHeight)
    return frameWidth * scale to frameHeight * scale
}

/** Büyütülmüş görüntünün durumu. Kaydırma, görüntünün ortasının kutunun ortasından uzaklığıdır. */
data class Zoom(val scale: Float = 1f, val x: Float = 0f, val y: Float = 0f) {
    /** [centerX], [centerY]: parmakların kutunun ortasına göre yeri; orası parmağın altında kalır. */
    fun by(
        factor: Float, panX: Float, panY: Float, centerX: Float, centerY: Float,
        content: Pair<Float, Float>, box: Pair<Float, Float>,
    ): Zoom {
        val next = (scale * factor).coerceIn(1f, MAX)
        val ratio = next / scale
        val roomX = max(0f, (content.first * next - box.first) / 2)
        val roomY = max(0f, (content.second * next - box.second) / 2)
        return Zoom(
            scale = next,
            x = (centerX - (centerX - x) * ratio + panX).coerceIn(-roomX, roomX),
            y = (centerY - (centerY - y) * ratio + panY).coerceIn(-roomY, roomY),
        )
    }

    companion object {
        const val MAX = 6f
        const val STEP = 2.5f
    }
}
