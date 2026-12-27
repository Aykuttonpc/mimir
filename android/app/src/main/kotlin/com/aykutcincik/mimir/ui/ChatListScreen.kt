package com.aykutcincik.mimir.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.call.group.GroupCalls
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.ConversationDto
import com.aykutcincik.mimir.ui.components.AnimatedListItem
import com.aykutcincik.mimir.ui.components.MimirAvatar
import com.aykutcincik.mimir.ui.components.MimirEmpty
import com.aykutcincik.mimir.ui.components.MimirTopBar
import com.aykutcincik.mimir.ui.components.ShimmerConversationCard
import com.aykutcincik.mimir.ui.components.mimirFieldColors
import com.aykutcincik.mimir.ui.components.rememberMountedState
import kotlinx.coroutines.launch

@Composable
fun ChatListScreen(
    accessToken: String,
    onOpenChat: (conversationId: String, displayName: String, isGroup: Boolean) -> Unit,
    onNewChat: () -> Unit,
    currentUserId: String? = null,
) {
    val scope = rememberCoroutineScope()
    val appContext = androidx.compose.ui.platform.LocalContext.current.applicationContext
    val api = remember(accessToken) { com.aykutcincik.mimir.Apis.messaging(accessToken) }
    val mounted = rememberMountedState()
    val rosters by GroupCalls.rosters.collectAsState()

    val items = remember { mutableStateListOf<ConversationDto>() }
    var loading by remember { mutableStateOf(false) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var searchQuery by remember { mutableStateOf("") }
    var searchOpen by remember { mutableStateOf(false) }

    val filtered by remember(searchQuery) {
        derivedStateOf {
            val q = searchQuery.trim().lowercase()
            if (q.isBlank()) items.toList()
            else items.filter {
                it.displayName.lowercase().contains(q) ||
                (it.lastMessageContent?.lowercase()?.contains(q) == true)
            }
        }
    }

    suspend fun reload() {
        loading = true
        errorText = null
        // Listeden önce okunur: bu arada açılan yeni bir sohbet silinmiş sanılmasın.
        val stored = currentUserId?.let { com.aykutcincik.mimir.crypto.MessageBox.conversations(it) } ?: emptySet()
        when (val r = api.listConversations()) {
            is ApiResult.Success -> {
                if (currentUserId != null) {
                    com.aykutcincik.mimir.crypto.MessageBox.forget(currentUserId, stored - r.value.map { it.id }.toSet())
                }
                // Son mesaj ve okunmamış sayısı cihazdaki kayıttan gelir; sunucu teslim ettiğini saklamaz.
                if (currentUserId != null) {
                    com.aykutcincik.mimir.crypto.MessageBox.sync(appContext, accessToken, currentUserId)
                }
                val readable = r.value.map { c ->
                    val summary = currentUserId?.let { com.aykutcincik.mimir.crypto.MessageBox.summary(it, c.id) }
                    val last = summary?.last
                    when {
                        summary == null -> c.copy(
                            lastMessageContent = com.aykutcincik.mimir.crypto.E2ee.preview(c.lastMessageContent),
                        )
                        last == null -> c.copy(lastMessageContent = null, unreadCount = summary.unread)
                        else -> c.copy(
                            lastMessageContent = com.aykutcincik.mimir.crypto.ffi.bodyPreview(last.content).take(80),
                            lastMessageAt = last.createdAt,
                            // Üye değişikliği satırı kimsenin mesajı değildir.
                            lastMessageFromMe = last.senderId == currentUserId && !last.id.startsWith("notice:"),
                            unreadCount = summary.unread,
                        )
                    }
                }.sortedByDescending { it.lastMessageAt ?: "" }
                items.clear(); items.addAll(readable)
            }
            is ApiResult.Error -> errorText = "Liste alınamadı (HTTP ${r.code})"
            is ApiResult.Failure -> errorText = "Bağlantı hatası: ${r.cause.message}"
        }
        loading = false
    }

    LaunchedEffect(Unit) { reload() }

    Scaffold(
        topBar = {
            MimirTopBar(
                title = if (searchOpen) "" else "Mesajlar",
                actions = {
                    if (searchOpen) {
                        OutlinedTextField(
                            value = searchQuery,
                            onValueChange = { searchQuery = it },
                            placeholder = { Text("Mesajlarda ara…") },
                            singleLine = true,
                            modifier = Modifier
                                .padding(end = 4.dp)
                                .width(240.dp),
                            shape = MaterialTheme.shapes.medium,
                            colors = mimirFieldColors(),
                        )
                        IconButton(onClick = { searchQuery = ""; searchOpen = false }) {
                            Icon(Icons.Default.Close, contentDescription = "Kapat")
                        }
                    } else {
                        IconButton(onClick = { searchOpen = true }) {
                            Icon(Icons.Default.Search, contentDescription = "Ara")
                        }
                        IconButton(onClick = { scope.launch { reload() } }, enabled = !loading) {
                            if (loading) CircularProgressIndicator(modifier = Modifier.size(20.dp))
                            else Icon(Icons.Default.Refresh, contentDescription = "Yenile")
                        }
                    }
                },
            )
        },
        floatingActionButton = {
            if (!searchOpen) {
                ExtendedFloatingActionButton(
                    onClick = onNewChat,
                    icon = { Icon(Icons.Default.Add, contentDescription = "Yeni sohbet") },
                    text = { Text("Yeni sohbet") },
                    containerColor = MaterialTheme.colorScheme.primary,
                    contentColor = MaterialTheme.colorScheme.onPrimary,
                )
            }
        },
    ) { padding ->
        Column(modifier = Modifier.fillMaxSize().padding(padding)) {
            if (errorText != null) {
                Text(
                    text = errorText!!,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.padding(16.dp),
                )
            }
            if (items.isEmpty() && loading) {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    items(6) { ShimmerConversationCard() }
                }
                return@Column
            }
            if (items.isEmpty() && !loading && errorText == null) {
                MimirEmpty(
                    title = "Henüz sohbet yok",
                    text = "Yeni sohbet başlatmak için + butonu",
                    modifier = Modifier.fillMaxSize(),
                )
                return@Column
            }
            if (filtered.isEmpty() && searchQuery.isNotBlank()) {
                Box(modifier = Modifier.fillMaxSize().padding(32.dp), contentAlignment = Alignment.Center) {
                    Text(
                        text = "\"$searchQuery\" bulunamadı",
                        style = MaterialTheme.typography.bodyLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                return@Column
            }
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp, vertical = 12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                itemsIndexed(filtered, key = { _, it -> it.id }) { idx, c ->
                    AnimatedListItem(visible = mounted.value, delayMillis = (idx * 30).coerceAtMost(300)) {
                        ConversationCard(
                            c = c,
                            calling = rosters[c.id]?.size ?: 0,
                            onClick = { onOpenChat(c.id, c.displayName, c.isGroup) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ConversationCard(c: ConversationDto, calling: Int, onClick: () -> Unit) {
    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surface,
        onClick = onClick,
    ) {
        Row(
            modifier = Modifier.padding(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (c.isGroup && c.pomodoro) {
                WellIcon(size = 40.dp)
            } else {
                MimirAvatar(username = c.displayName, group = c.isGroup)
            }
            Spacer(Modifier.size(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = if (c.isGroup) c.displayName else "@${c.displayName}",
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val preview = c.lastMessageContent ?: "(mesaj yok)"
                Text(
                    text = when {
                        calling > 0 -> "$calling kişi aramada"
                        c.lastMessageFromMe -> "Sen: $preview"
                        else -> preview
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = if (calling > 0) MaterialTheme.colorScheme.tertiary else MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (c.isGroup) {
                    Text(
                        text = if (c.pomodoro) "Pomodoro odası · ${c.memberCount} üye" else "${c.memberCount} üye",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            if (c.unreadCount > 0) {
                Spacer(Modifier.size(8.dp))
                Box(
                    modifier = Modifier
                        .defaultMinSize(minWidth = 24.dp, minHeight = 24.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.secondary)
                        .padding(horizontal = 6.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = if (c.unreadCount > 99) "99+" else c.unreadCount.toString(),
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.Bold,
                        color = MaterialTheme.colorScheme.onSecondary,
                    )
                }
            }
        }
    }
}
