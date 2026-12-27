package com.aykutcincik.mimir.ui.call

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.CallEnd
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.ui.components.MimirAvatar

/** Gelen birebir arama. Sunucu susana ya da kullanıcı seçene dek öteki ekranların üstünde kalır. */
@Composable
fun RingScreen(caller: String, inCall: Boolean, onDecline: () -> Unit, onAnswer: () -> Unit) {
    val colors = themedCallColors()
    // Yanlışlıkla geri basmak aramayı ne kapatsın ne de altındaki ekranı değiştirsin.
    BackHandler {}
    val focus = LocalFocusManager.current
    LaunchedEffect(Unit) { focus.clearFocus() }
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Column(Modifier.fillMaxSize().safeDrawingPadding(), horizontalAlignment = Alignment.CenterHorizontally) {
            Column(
                modifier = Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(24.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
            ) {
                MimirAvatar(username = caller, size = 128.dp)
                Text(
                    text = "$caller seni arıyor",
                    style = MaterialTheme.typography.headlineMedium,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.semantics {
                        heading()
                        liveRegion = LiveRegionMode.Assertive
                    },
                )
                Text(
                    text = if (inCall) "Açarsan süren araman kapanır." else "Açınca mikrofonun açılır, kameran kapalı başlar.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 16.dp),
                horizontalArrangement = Arrangement.SpaceEvenly,
            ) {
                CallButton(Icons.Filled.CallEnd, "Reddet", colors.alert, colors.onAlert, colors.label, size = 76.dp, onClick = onDecline)
                CallButton(Icons.Filled.Call, "Aç", colors.accept, colors.onAccept, colors.label, size = 76.dp, onClick = onAnswer)
            }
        }
    }
}
