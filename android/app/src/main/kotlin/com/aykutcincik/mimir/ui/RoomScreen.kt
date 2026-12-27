package com.aykutcincik.mimir.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Tab
import androidx.compose.material3.TabRow
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.aykutcincik.mimir.R
import com.aykutcincik.mimir.call.group.GroupCalls
import com.aykutcincik.mimir.room.RoomHost

/** Pomodoro odası; içeriği PC ile ortak sayfa çizer. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RoomScreen(conversationId: String, title: String, plan: Boolean, onBack: () -> Unit) {
    val chat by rememberUpdatedState(onBack)
    DisposableEffect(Unit) {
        GroupCalls.listen(true)
        RoomHost.openChat = { chat() }
        onDispose {
            GroupCalls.listen(false)
            RoomHost.openChat = null
        }
    }
    BackHandler { RoomHost.back(onBack) }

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
                factory = { RoomHost.attach(it, RoomHost.Room(conversationId, title, dark, plan)) },
                onRelease = { RoomHost.detach(conversationId) },
            )
        }
    }
}

/** Mimir'in Hikâyesi; oda sayfasını odaya bağlanmadan kullanır. */
@Composable
fun StoryScreen(onBack: () -> Unit) {
    val close by rememberUpdatedState(onBack)
    DisposableEffect(Unit) {
        RoomHost.closeStory = { close() }
        onDispose { RoomHost.closeStory = null }
    }
    BackHandler { RoomHost.back() }
    AndroidView(
        modifier = Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background).systemBarsPadding(),
        factory = { RoomHost.attach(it, RoomHost.STORY) },
        onRelease = { RoomHost.detach(RoomHost.STORY.id) },
    )
}

/** Pomodoro grubunun sekmeleri; Oda ve Planlama'da aynı sırayı ortak sayfa çizer. */
@Composable
fun RoomTabs(onRoom: () -> Unit, onPlan: () -> Unit) {
    TabRow(selectedTabIndex = 1, containerColor = MaterialTheme.colorScheme.background) {
        Tab(selected = false, onClick = onRoom, text = { Text("Oda") })
        Tab(selected = true, onClick = {}, text = { Text("Sohbet") })
        Tab(selected = false, onClick = onPlan, text = { Text("Planlama") })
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
