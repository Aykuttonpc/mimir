package com.aykutcincik.mimir.ui.call

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ScreenShare
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.MicOff
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.call.group.GroupCalls

/** Arama ekranından çıkınca da aramada olduğu, ekranının paylaşıldığı unutulmasın. */
@Composable
fun ActiveCallBanner(active: GroupCalls.Active, modifier: Modifier = Modifier, onOpen: () -> Unit) {
    val sharing = active.call.view?.screen == true
    val tint = if (sharing) MaterialTheme.colorScheme.onErrorContainer else MaterialTheme.colorScheme.onPrimaryContainer
    Surface(
        color = if (sharing) MaterialTheme.colorScheme.errorContainer else MaterialTheme.colorScheme.primaryContainer,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = modifier.padding(start = 16.dp, end = 8.dp, top = 4.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                imageVector = when {
                    sharing -> Icons.AutoMirrored.Filled.ScreenShare
                    active.call.muted -> Icons.Filled.MicOff
                    else -> Icons.Filled.Mic
                },
                contentDescription = if (active.call.muted) "Mikrofonun kapalı" else "Mikrofonun açık",
                tint = tint,
                modifier = Modifier.size(20.dp),
            )
            Text(
                text = if (sharing) "Ekranın paylaşılıyor: ${active.title}" else "Aramadasın: ${active.title}",
                style = MaterialTheme.typography.bodySmall,
                color = tint,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(start = 10.dp),
            )
            if (sharing) TextButton(onClick = { GroupCalls.setScreen(false) }) { Text("Durdur", color = tint) }
            TextButton(onClick = onOpen) { Text("Aç", color = tint) }
            TextButton(onClick = { GroupCalls.leave() }) { Text("Ayrıl", color = tint) }
        }
    }
}
