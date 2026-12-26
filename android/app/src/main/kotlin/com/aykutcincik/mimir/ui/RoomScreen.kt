package com.aykutcincik.mimir.ui

import android.Manifest
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.aykutcincik.mimir.R
import com.aykutcincik.mimir.room.RoomHost

/** Pomodoro odası ya da yalnızca grup araması; içeriği PC ile ortak sayfa çizer. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RoomScreen(conversationId: String, title: String, pomodoro: Boolean, onBack: () -> Unit) {
    var answer by remember { mutableStateOf<((Boolean) -> Unit)?>(null) }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        answer?.invoke(granted)
        answer = null
    }
    DisposableEffect(Unit) {
        RoomHost.askMicrophone = { reply ->
            answer = reply
            permission.launch(Manifest.permission.RECORD_AUDIO)
        }
        onDispose { RoomHost.askMicrophone = null }
    }
    BackHandler(onBack = onBack)

    val dark = MaterialTheme.colorScheme.background.luminance() < 0.5f
    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(title, style = MaterialTheme.typography.titleMedium, maxLines = 1) },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Geri")
                    }
                },
                colors = TopAppBarDefaults.centerAlignedTopAppBarColors(containerColor = MaterialTheme.colorScheme.background),
            )
        },
    ) { padding ->
        key(conversationId, dark) {
            AndroidView(
                modifier = Modifier.fillMaxSize().padding(padding).imePadding(),
                factory = { RoomHost.attach(it, RoomHost.Room(conversationId, title, pomodoro, dark)) },
                onRelease = { RoomHost.detach(conversationId) },
            )
        }
    }
}

/** Odadan çıkınca da aramada olduğu unutulmasın. */
@Composable
fun ActiveCallBanner(voice: RoomHost.Voice, onOpen: () -> Unit) {
    Surface(color = MaterialTheme.colorScheme.primaryContainer, modifier = Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.padding(start = 16.dp, end = 8.dp, top = 4.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "${if (voice.muted) "🔇" else "🎙"} Aramadasın: ${voice.title}",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onPrimaryContainer,
                maxLines = 1,
                modifier = Modifier.weight(1f),
            )
            TextButton(onClick = onOpen) { Text("Aç") }
            TextButton(onClick = { RoomHost.leaveCall() }) { Text("Ayrıl") }
        }
    }
}

/** Pomodoro odasının işareti: Mimir'in bilgelik kuyusu. */
@Composable
fun WellIcon(description: String? = null, size: Dp = 28.dp) {
    Image(
        painterResource(R.drawable.odul_kuyu),
        contentDescription = description,
        modifier = Modifier.size(size),
    )
}
