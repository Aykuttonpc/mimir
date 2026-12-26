package com.aykutcincik.mimir.ui.call

import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.viewinterop.AndroidView
import com.aykutcincik.mimir.call.CallDevices
import org.webrtc.VideoTrack

/** Kutuya sığan görüntü: çoğu görünecekse kutuyu doldurur, yoksa kırpılmadan ortalanır. */
@Composable
fun VideoPane(track: VideoTrack, modifier: Modifier = Modifier, mirror: Boolean = false, whole: Boolean = false, detailed: Boolean = false) {
    var frame by remember(track) { mutableStateOf(IntSize.Zero) }
    BoxWithConstraints(modifier.clipToBounds(), contentAlignment = Alignment.Center) {
        val box = constraints.maxWidth.toFloat() to constraints.maxHeight.toFloat()
        val fill = frame == IntSize.Zero || (!whole && fills(frame.width, frame.height, box.first, box.second))
        val size = if (fill) Modifier.fillMaxSize() else with(LocalDensity.current) {
            val (width, height) = fitInside(frame.width, frame.height, box.first, box.second)
            Modifier.size(width.toDp(), height.toDp())
        }
        val egl = CallDevices.factory(LocalContext.current).eglBaseContext
        AndroidView(
            modifier = size,
            factory = { VideoTexture(it, egl) },
            update = { view ->
                view.detailed = detailed
                view.onFrameSize = { width, height -> frame = IntSize(width, height) }
                view.setMirror(mirror)
                view.track = track
            },
            onRelease = VideoTexture::release,
        )
    }
}

/** Büyük görüntü: iki parmakla büyür, çift dokunuş yakınlaştırır ve geri döner, tek dokunuş [onTap]. */
@Composable
fun ZoomPane(track: VideoTrack, label: String, modifier: Modifier = Modifier, mirror: Boolean = false, onTap: (() -> Unit)? = null) {
    var zoom by remember(track) { mutableStateOf(Zoom()) }
    var area by remember { mutableStateOf(IntSize.Zero) }
    val tapped by rememberUpdatedState(onTap)

    // Kenar boşlukları da görüntüden sayılır; ölçüsü kareye bağlı olmayan sade bir sınır yeter.
    fun change(factor: Float, pan: Offset, at: Offset) {
        val box = area.width.toFloat() to area.height.toFloat()
        zoom = zoom.by(factor, pan.x, pan.y, at.x - box.first / 2, at.y - box.second / 2, box, box)
    }
    fun toggle(at: Offset) {
        if (zoom.scale > 1f) zoom = Zoom() else change(Zoom.STEP, Offset.Zero, at)
    }

    Box(
        modifier
            .clipToBounds()
            .onSizeChanged {
                area = it
                zoom = Zoom()
            }
            .pointerInput(track) {
                detectTapGestures(onDoubleTap = { toggle(it) }, onTap = { tapped?.invoke() })
            }
            .pointerInput(track) {
                detectTransformGestures { at, pan, factor, _ -> change(factor, pan, at) }
            }
            .semantics {
                contentDescription = label
                onTap?.let { onClick("Düğmeleri göster ya da gizle") { it(); true } }
                customActions = listOf(
                    CustomAccessibilityAction(if (zoom.scale > 1f) "Uzaklaştır" else "Yakınlaştır") {
                        toggle(Offset(area.width / 2f, area.height / 2f))
                        true
                    },
                )
            },
    ) {
        VideoPane(
            track,
            Modifier.fillMaxSize().graphicsLayer {
                scaleX = zoom.scale
                scaleY = zoom.scale
                translationX = zoom.x
                translationY = zoom.y
            },
            mirror = mirror,
            whole = true,
            detailed = true,
        )
    }
}
