package com.aykutcincik.mimir.ui

import android.Manifest
import android.util.Rational
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.CallEnd
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.call.CallDevices
import com.aykutcincik.mimir.call.CallManager
import com.aykutcincik.mimir.call.webrtc.session.CallSession
import com.aykutcincik.mimir.ui.call.AudioRouteButton
import com.aykutcincik.mimir.ui.call.CallButton
import com.aykutcincik.mimir.ui.call.CallColors
import com.aykutcincik.mimir.ui.call.CallNotice
import com.aykutcincik.mimir.ui.call.CameraButton
import com.aykutcincik.mimir.ui.call.ControlRow
import com.aykutcincik.mimir.ui.call.KeepScreenOn
import com.aykutcincik.mimir.ui.call.LeaveButton
import com.aykutcincik.mimir.ui.call.MicButton
import com.aykutcincik.mimir.ui.call.NO_CAMERA
import com.aykutcincik.mimir.ui.call.NO_MICROPHONE
import com.aykutcincik.mimir.ui.call.Pip
import com.aykutcincik.mimir.ui.call.ScreenButton
import com.aykutcincik.mimir.ui.call.SwitchCameraButton
import com.aykutcincik.mimir.ui.call.VideoPane
import com.aykutcincik.mimir.ui.call.ZoomPane
import com.aykutcincik.mimir.ui.call.rememberPermitted
import com.aykutcincik.mimir.ui.call.rememberScreenAsk
import com.aykutcincik.mimir.ui.components.MimirAvatar
import kotlinx.coroutines.delay

private val CallRed = Color(0xFFA3271F)
private val CallGreen = Color(0xFF28603F)

private val Colors = CallColors(
    plain = Color.White.copy(alpha = 0.2f), onPlain = Color.White,
    alert = CallRed, onAlert = Color.White,
    accept = CallGreen, onAccept = Color.White,
    label = Color.White,
)

/**
 * Tek ekran tüm call state'lerini handle eder.
 * State CallSession.State.Idle → onClose çağrılır (parent dismiss).
 */
@Composable
fun CallScreen(onClose: () -> Unit) {
    val state by CallManager.state.collectAsState()
    val ctx = LocalContext.current

    LaunchedEffect(state) {
        if (state is CallSession.State.Idle) onClose()
    }

    BackHandler {
        when (state) {
            is CallSession.State.Idle, is CallSession.State.Ended -> onClose()
            is CallSession.State.Outgoing, is CallSession.State.Connecting -> CallManager.hangup()
            is CallSession.State.Incoming -> CallManager.rejectIncoming()
            is CallSession.State.Connected -> Pip.stepAside(ctx)
        }
    }

    // Yazılar görüntünün üstünde beyaz kaldığı için zemin iki temada da koyu.
    val gradient = Brush.verticalGradient(listOf(Color(0xFF1F3D5E), Color(0xFF0D1319)))

    val remoteVideo by CallManager.remoteVideo.collectAsState()
    val localVideo by CallManager.localVideo.collectAsState()
    val front by CallManager.frontCamera.collectAsState()
    val shown by CallManager.shown.collectAsState()
    val small by Pip.small.collectAsState()
    val audio = CallDevices.audio(ctx)
    val held by audio.held.collectAsState()
    val connected = state is CallSession.State.Connected
    val watching = remoteVideo != null || localVideo != null
    // Paylaşılan ekrana bakarken düğmeler dokununca çekilir.
    var bare by remember { mutableStateOf(false) }

    LaunchedEffect(remoteVideo == null) { if (remoteVideo == null) bare = false }
    LaunchedEffect(watching) { audio.setWatching(watching) }
    KeepScreenOn(watching)
    SideEffect {
        Pip.shape = if (connected && remoteVideo != null && shown != CallSession.Shown.SCREEN) Rational(3, 4) else null
    }
    DisposableEffect(Unit) {
        onDispose {
            Pip.shape = null
            audio.setWatching(false)
        }
    }

    Box(modifier = Modifier.fillMaxSize().background(gradient)) {
        remoteVideo?.let {
            if (small) VideoPane(it, Modifier.fillMaxSize())
            else ZoomPane(it, "Karşının görüntüsü. İki parmakla büyütebilirsin.", Modifier.fillMaxSize(), onTap = { bare = !bare })
        }
        if (small) return@Box
        localVideo?.let {
            VideoPane(
                track = it,
                mirror = front,
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .safeDrawingPadding()
                    .padding(top = 48.dp, end = 16.dp)
                    .size(width = 110.dp, height = 160.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .semantics { contentDescription = "Kendi görüntün" },
            )
        }
        when (val s = state) {
            is CallSession.State.Outgoing -> Content("@${s.peerUsername}", "aranıyor…", s.peerUsername, ringing = true) {
                LeaveButton("Vazgeç", Colors) { CallManager.hangup() }
            }
            is CallSession.State.Incoming -> Content("@${s.peerUsername}", "geliyor…", s.peerUsername, ringing = true) {
                val withMicrophone = rememberPermitted(Manifest.permission.RECORD_AUDIO, NO_MICROPHONE)
                CallButton(Icons.Filled.CallEnd, "Reddet", CallRed, Color.White, Color.White, size = 76.dp) { CallManager.rejectIncoming() }
                CallButton(Icons.Filled.Call, "Yanıtla", CallGreen, Color.White, Color.White, size = 76.dp) {
                    withMicrophone { CallManager.acceptIncoming() }
                }
            }
            is CallSession.State.Connecting -> Content("@${s.peerUsername}", "bağlanıyor…", s.peerUsername, ringing = true) {
                LeaveButton("Aramayı bitir", Colors) { CallManager.hangup() }
            }
            is CallSession.State.Connected -> if (!bare) {
                var elapsedMs by remember { mutableLongStateOf(0L) }
                LaunchedEffect(s.startedAt) {
                    while (true) {
                        elapsedMs = System.currentTimeMillis() - s.startedAt
                        delay(500)
                    }
                }
                val time = String.format("%02d:%02d", elapsedMs / 60_000, (elapsedMs / 1_000) % 60)
                Content(
                    title = "@${s.peerUsername}",
                    subtitle = time,
                    username = s.peerUsername,
                    ringing = false,
                    showAvatar = remoteVideo == null,
                    notices = {
                        if (shown == CallSession.Shown.SCREEN) CallNotice("Ekranın paylaşılıyor", "Durdur") { CallManager.stopScreen() }
                        if (held) CallNotice("Telefon görüşmesi sürüyor; ses durduruldu", "Devam et") { audio.resume() }
                    },
                ) { InCallButtons(shown) }
            }
            is CallSession.State.Ended -> Content(s.reason, "kapandı", "?", ringing = false) {
                LeaveButton("Kapat", Colors, onClose)
            }
            is CallSession.State.Idle -> {}
        }
    }
}

@Composable
private fun InCallButtons(shown: CallSession.Shown) {
    val muted by CallManager.muted.collectAsState()
    val withCamera = rememberPermitted(Manifest.permission.CAMERA, NO_CAMERA)
    val askScreen = rememberScreenAsk { CallManager.shareScreen(it) }
    val camera = shown == CallSession.Shown.CAMERA
    val screen = shown == CallSession.Shown.SCREEN

    MicButton(muted, Colors) { CallManager.setMuted(!muted) }
    CameraButton(camera, pending = false, Colors) {
        if (camera) CallManager.setCameraEnabled(false) else withCamera { CallManager.setCameraEnabled(true) }
    }
    if (camera) SwitchCameraButton(Colors) { CallManager.switchCamera() }
    ScreenButton(screen, pending = false, Colors) { if (screen) CallManager.stopScreen() else askScreen() }
    AudioRouteButton(Colors)
    LeaveButton("Aramayı bitir", Colors) { CallManager.hangup() }
}

@Composable
private fun Content(
    title: String,
    subtitle: String,
    username: String,
    ringing: Boolean,
    showAvatar: Boolean = true,
    notices: @Composable () -> Unit = {},
    buttons: @Composable () -> Unit,
) {
    Column(
        modifier = Modifier.fillMaxSize().safeDrawingPadding(),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        notices()
        Column(
            modifier = Modifier.weight(1f).fillMaxWidth().padding(16.dp),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            if (showAvatar) {
                Box(contentAlignment = Alignment.Center, modifier = Modifier.weight(1f, fill = false)) {
                    if (ringing) {
                        Box(Modifier.size(164.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.18f)))
                    }
                    MimirAvatar(username = username, size = 140.dp)
                }
                Text(
                    text = title,
                    style = MaterialTheme.typography.headlineMedium,
                    color = Color.White,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.padding(top = 32.dp).semantics { heading() },
                )
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodyLarge.copy(fontFeatureSettings = "tnum"),
                    color = Color.White.copy(alpha = 0.85f),
                    // Çalma ve bağlanma okunur; her saniye değişen süre okunmaz.
                    modifier = Modifier.padding(top = 8.dp).semantics { if (ringing) liveRegion = LiveRegionMode.Polite },
                )
            } else {
                Spacer(Modifier.weight(1f))
            }
        }
        ControlRow(buttons)
        Spacer(Modifier.padding(bottom = 16.dp))
    }
}
