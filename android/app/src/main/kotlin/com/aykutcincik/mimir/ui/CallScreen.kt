package com.aykutcincik.mimir.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.CallEnd
import androidx.compose.material.icons.filled.Cameraswitch
import androidx.compose.material.icons.filled.Videocam
import androidx.compose.material.icons.filled.VideocamOff
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.MicOff
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.runtime.DisposableEffect
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.core.content.ContextCompat
import org.webrtc.RendererCommon
import org.webrtc.SurfaceViewRenderer
import org.webrtc.VideoTrack
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.call.CallManager
import com.aykutcincik.mimir.call.webrtc.session.CallSession
import com.aykutcincik.mimir.ui.components.MimirAvatar
import kotlinx.coroutines.delay

/**
 * Tek ekran tüm call state'lerini handle eder.
 * State CallSession.State.Idle → onClose çağrılır (parent dismiss).
 */
@Composable
fun CallScreen(onClose: () -> Unit) {
    val state by CallManager.state.collectAsState()

    LaunchedEffect(state) {
        if (state is CallSession.State.Idle) onClose()
    }

    BackHandler(enabled = state !is CallSession.State.Connected) {
        when (state) {
            is CallSession.State.Idle, is CallSession.State.Ended -> onClose()
            is CallSession.State.Outgoing, is CallSession.State.Connecting -> CallManager.hangup()
            is CallSession.State.Incoming -> CallManager.rejectIncoming()
            else -> {}
        }
    }

    val gradient = Brush.verticalGradient(
        colors = listOf(
            MaterialTheme.colorScheme.primary,
            MaterialTheme.colorScheme.tertiary,
            MaterialTheme.colorScheme.background,
        ),
    )

    val remoteVideo by CallManager.remoteVideo.collectAsState()
    val localVideo by CallManager.localVideo.collectAsState()

    Box(modifier = Modifier.fillMaxSize().background(gradient)) {
        remoteVideo?.let { VideoView(track = it, mirror = false, overlay = false, modifier = Modifier.fillMaxSize()) }
        localVideo?.let {
            VideoView(
                track = it,
                mirror = true,
                overlay = true,
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(top = 48.dp, end = 16.dp)
                    .size(width = 110.dp, height = 160.dp)
                    .clip(RoundedCornerShape(16.dp)),
            )
        }
        when (val s = state) {
            is CallSession.State.Outgoing -> Content(
                title = "@${s.peerUsername}",
                subtitle = "aranıyor…",
                username = s.peerUsername,
                pulsing = true,
                showAccept = false,
                onHangup = { CallManager.hangup() },
            )
            is CallSession.State.Incoming -> Content(
                title = "@${s.peerUsername}",
                subtitle = "geliyor…",
                username = s.peerUsername,
                pulsing = true,
                showAccept = true,
                onAccept = { CallManager.acceptIncoming() },
                onHangup = { CallManager.rejectIncoming() },
            )
            is CallSession.State.Connecting -> Content(
                title = "@${s.peerUsername}",
                subtitle = "bağlanıyor…",
                username = s.peerUsername,
                pulsing = true,
                showAccept = false,
                onHangup = { CallManager.hangup() },
            )
            is CallSession.State.Connected -> {
                var elapsedMs by remember { mutableLongStateOf(0L) }
                LaunchedEffect(s.startedAt) {
                    while (true) {
                        elapsedMs = System.currentTimeMillis() - s.startedAt
                        delay(500)
                    }
                }
                val mins = elapsedMs / 60_000
                val secs = (elapsedMs / 1_000) % 60
                Content(
                    title = "@${s.peerUsername}",
                    subtitle = String.format("%02d:%02d", mins, secs),
                    username = s.peerUsername,
                    pulsing = false,
                    showAccept = false,
                    showInCallActions = true,
                    showAvatar = remoteVideo == null,
                    cameraOn = localVideo != null,
                    onHangup = { CallManager.hangup() },
                )
            }
            is CallSession.State.Ended -> Content(
                title = s.reason,
                subtitle = "kapandı",
                username = "?",
                pulsing = false,
                showAccept = false,
                onHangup = onClose,
            )
            is CallSession.State.Idle -> {}
        }
    }
}

@Composable
private fun Content(
    title: String,
    subtitle: String,
    username: String,
    pulsing: Boolean,
    showAccept: Boolean,
    showInCallActions: Boolean = false,
    showAvatar: Boolean = true,
    cameraOn: Boolean = false,
    onAccept: (() -> Unit)? = null,
    onHangup: () -> Unit,
) {
    Column(
        modifier = Modifier.fillMaxSize().padding(32.dp),
        verticalArrangement = Arrangement.SpaceBetween,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Spacer(Modifier.height(80.dp))

        if (!showAvatar) Spacer(Modifier.weight(1f)) else Box(contentAlignment = Alignment.Center) {
            if (pulsing) {
                val transition = rememberInfiniteTransition(label = "call-pulse")
                val pulseScale by transition.animateFloat(
                    initialValue = 1f,
                    targetValue = 1.4f,
                    animationSpec = infiniteRepeatable(
                        animation = tween(1500, easing = LinearEasing),
                        repeatMode = RepeatMode.Reverse,
                    ),
                    label = "pulse",
                )
                Box(
                    modifier = Modifier
                        .size(160.dp)
                        .scale(pulseScale)
                        .clip(CircleShape)
                        .background(Color.White.copy(alpha = 0.18f)),
                )
            }
            MimirAvatar(username = username, size = 140.dp)
        }

        if (showAvatar) Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(
                text = title,
                style = MaterialTheme.typography.headlineMedium.copy(fontWeight = FontWeight.Bold),
                color = Color.White,
            )
            Spacer(Modifier.size(8.dp))
            Text(
                text = subtitle,
                style = MaterialTheme.typography.titleMedium,
                color = Color.White.copy(alpha = 0.85f),
            )
        }

        Row(
            modifier = Modifier.fillMaxWidth().padding(bottom = 24.dp),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (showInCallActions) {
                var muted by remember { mutableStateOf(false) }
                CircleButton(
                    icon = if (muted) Icons.Filled.MicOff else Icons.Filled.Mic,
                    bg = Color.White.copy(alpha = 0.2f),
                    fg = Color.White,
                ) {
                    muted = !muted
                    CallManager.setMuted(muted)
                }

                val context = LocalContext.current
                val askCamera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
                    if (granted) CallManager.setCameraEnabled(true)
                }
                CircleButton(
                    icon = if (cameraOn) Icons.Filled.Videocam else Icons.Filled.VideocamOff,
                    bg = Color.White.copy(alpha = 0.2f),
                    fg = Color.White,
                ) {
                    when {
                        cameraOn -> CallManager.setCameraEnabled(false)
                        ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) ==
                            PackageManager.PERMISSION_GRANTED -> CallManager.setCameraEnabled(true)
                        else -> askCamera.launch(Manifest.permission.CAMERA)
                    }
                }
            }

            CircleButton(
                icon = Icons.Filled.CallEnd,
                bg = Color(0xFFE53935),
                fg = Color.White,
                size = 76.dp,
                onClick = onHangup,
            )

            if (showAccept && onAccept != null) {
                CircleButton(
                    icon = Icons.Filled.Call,
                    bg = Color(0xFF4CAF50),
                    fg = Color.White,
                    size = 76.dp,
                    onClick = onAccept,
                )
            }

            if (showInCallActions && cameraOn) {
                CircleButton(
                    icon = Icons.Filled.Cameraswitch,
                    bg = Color.White.copy(alpha = 0.2f),
                    fg = Color.White,
                ) { CallManager.switchCamera() }
            }

            if (showInCallActions) {
                // Default speakerphone on (setupAudioRouting'de set ediliyor)
                var speakerOn by remember { mutableStateOf(CallManager.isSpeakerphoneOn.takeIf { it } ?: true) }
                CircleButton(
                    icon = if (speakerOn) Icons.AutoMirrored.Filled.VolumeUp else Icons.AutoMirrored.Filled.VolumeOff,
                    bg = Color.White.copy(alpha = 0.2f),
                    fg = Color.White,
                ) {
                    speakerOn = !speakerOn
                    CallManager.setSpeakerphone(speakerOn)
                }
            }
        }
    }
}

@Composable
private fun CircleButton(
    icon: ImageVector,
    bg: Color,
    fg: Color,
    size: Dp = 60.dp,
    onClick: () -> Unit,
) {
    IconButton(
        onClick = onClick,
        modifier = Modifier.size(size),
        colors = IconButtonDefaults.filledIconButtonColors(containerColor = bg, contentColor = fg),
    ) {
        Icon(icon, contentDescription = null, modifier = Modifier.size(size * 0.45f))
    }
}

@Composable
private fun VideoView(track: VideoTrack, mirror: Boolean, overlay: Boolean, modifier: Modifier = Modifier) {
    val egl = CallManager.eglContext ?: return
    val context = LocalContext.current
    val renderer = remember {
        SurfaceViewRenderer(context).apply {
            init(egl, null)
            setScalingType(RendererCommon.ScalingType.SCALE_ASPECT_FILL)
            setEnableHardwareScaler(true)
            setMirror(mirror)
            // Küçük önizleme, tam ekran görüntünün üstünde kalmalı.
            if (overlay) setZOrderMediaOverlay(true)
        }
    }
    DisposableEffect(track) {
        runCatching { track.addSink(renderer) }
        // Arama bitince kanal bizden önce serbest bırakılmış olabilir.
        onDispose { runCatching { track.removeSink(renderer) } }
    }
    DisposableEffect(Unit) { onDispose { renderer.release() } }
    AndroidView(factory = { renderer }, modifier = modifier)
}
