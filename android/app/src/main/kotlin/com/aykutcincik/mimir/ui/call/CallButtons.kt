package com.aykutcincik.mimir.ui.call

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ScreenShare
import androidx.compose.material.icons.automirrored.filled.StopScreenShare
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Bluetooth
import androidx.compose.material.icons.filled.CallEnd
import androidx.compose.material.icons.filled.Cameraswitch
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.CloseFullscreen
import androidx.compose.material.icons.filled.Headset
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.MicOff
import androidx.compose.material.icons.filled.PhoneInTalk
import androidx.compose.material.icons.filled.Videocam
import androidx.compose.material.icons.filled.VideocamOff
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.call.CallDevices
import com.aykutcincik.mimir.call.webrtc.audio.AudioRoute

/** Düğmenin renkleri: birebir arama koyu zeminde, grup araması temanın zemininde çizilir. */
data class CallColors(
    val plain: Color, val onPlain: Color,
    val alert: Color, val onAlert: Color,
    val accept: Color, val onAccept: Color,
    val label: Color,
)

@Composable
fun themedCallColors() = with(MaterialTheme.colorScheme) {
    CallColors(surfaceVariant, onSurfaceVariant, error, onError, primary, onPrimary, onBackground)
}

/** Yuvarlak simge ve altında yazısı. Yazı ekran okuyucuya da adını verir. */
@Composable
fun CallButton(
    icon: ImageVector,
    label: String,
    circle: Color,
    onCircle: Color,
    labelColor: Color,
    size: Dp = 56.dp,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    Column(
        modifier = Modifier
            .width(84.dp)
            .clip(RoundedCornerShape(14.dp))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .alpha(if (enabled) 1f else 0.5f)
            .padding(vertical = 6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.size(size).clip(CircleShape).background(circle), contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = null, tint = onCircle, modifier = Modifier.size(size * 0.45f))
        }
        Text(
            text = label,
            style = MaterialTheme.typography.labelMedium,
            color = labelColor,
            textAlign = TextAlign.Center,
            maxLines = 2,
            minLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 6.dp),
        )
    }
}

@Composable
fun MicButton(muted: Boolean, colors: CallColors, onClick: () -> Unit) = CallButton(
    icon = if (muted) Icons.Filled.MicOff else Icons.Filled.Mic,
    label = if (muted) "Mikrofonu aç" else "Mikrofonu kapat",
    circle = if (muted) colors.alert else colors.plain,
    onCircle = if (muted) colors.onAlert else colors.onPlain,
    labelColor = colors.label,
    onClick = onClick,
)

@Composable
fun CameraButton(on: Boolean, pending: Boolean, colors: CallColors, onClick: () -> Unit) = CallButton(
    icon = if (on) Icons.Filled.Videocam else Icons.Filled.VideocamOff,
    label = when {
        pending -> "Kamera açılıyor"
        on -> "Kamerayı kapat"
        else -> "Kamerayı aç"
    },
    circle = if (on) colors.accept else colors.plain,
    onCircle = if (on) colors.onAccept else colors.onPlain,
    labelColor = colors.label,
    enabled = !pending,
    onClick = onClick,
)

@Composable
fun SwitchCameraButton(colors: CallColors, onClick: () -> Unit) =
    CallButton(Icons.Filled.Cameraswitch, "Kamerayı çevir", colors.plain, colors.onPlain, colors.label, onClick = onClick)

@Composable
fun ScreenButton(on: Boolean, pending: Boolean, colors: CallColors, onClick: () -> Unit) = CallButton(
    icon = if (on) Icons.AutoMirrored.Filled.StopScreenShare else Icons.AutoMirrored.Filled.ScreenShare,
    label = when {
        pending -> "Paylaşım başlıyor"
        on -> "Paylaşımı durdur"
        else -> "Ekranı paylaş"
    },
    circle = if (on) colors.alert else colors.plain,
    onCircle = if (on) colors.onAlert else colors.onPlain,
    labelColor = colors.label,
    enabled = !pending,
    onClick = onClick,
)

@Composable
fun UnpinButton(colors: CallColors, onClick: () -> Unit) =
    CallButton(Icons.Filled.CloseFullscreen, "Küçült", colors.plain, colors.onPlain, colors.label, onClick = onClick)

@Composable
fun LeaveButton(label: String, colors: CallColors, onClick: () -> Unit) =
    CallButton(Icons.Filled.CallEnd, label, colors.alert, colors.onAlert, colors.label, onClick = onClick)

private fun routeName(route: AudioRoute) = when (route) {
    AudioRoute.WIRED -> "Kulaklık"
    AudioRoute.BLUETOOTH -> "Bluetooth"
    AudioRoute.SPEAKER -> "Hoparlör"
    AudioRoute.EARPIECE -> "Ahize"
}

private fun routeIcon(route: AudioRoute) = when (route) {
    AudioRoute.WIRED -> Icons.Filled.Headset
    AudioRoute.BLUETOOTH -> Icons.Filled.Bluetooth
    AudioRoute.SPEAKER -> Icons.AutoMirrored.Filled.VolumeUp
    AudioRoute.EARPIECE -> Icons.Filled.PhoneInTalk
}

/** Sesin nereden geldiği; iki seçenek varsa dokununca değişir, fazlası için liste açılır. */
@Composable
fun AudioRouteButton(colors: CallColors) {
    val audio = CallDevices.audio(LocalContext.current)
    val routes by audio.routes.collectAsState()
    val current = routes.current ?: return
    var open by remember { mutableStateOf(false) }
    Box {
        CallButton(routeIcon(current), "Ses: ${routeName(current)}", colors.plain, colors.onPlain, colors.label, enabled = routes.available.size > 1) {
            if (routes.available.size == 2) audio.select(routes.available.first { it != current }) else open = true
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            for (route in routes.available) {
                DropdownMenuItem(
                    text = { Text(routeName(route)) },
                    leadingIcon = { Icon(routeIcon(route), contentDescription = null) },
                    trailingIcon = { if (route == current) Icon(Icons.Filled.Check, contentDescription = "Seçili") },
                    onClick = {
                        audio.select(route)
                        open = false
                    },
                )
            }
        }
    }
}
