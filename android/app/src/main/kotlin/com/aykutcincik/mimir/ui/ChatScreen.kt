package com.aykutcincik.mimir.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.Group
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
import com.aykutcincik.mimir.ui.components.MimirAvatar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.crypto.E2ee
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.crypto.MessageBox
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.MessageDto
import com.aykutcincik.mimir.data.SendPolicy
import com.aykutcincik.mimir.realtime.RealtimeClient
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val TYPING_PAUSE_MS = 2500L  // 2.5sn input pause → typing=false

/**
 * Sprint #14: Conversation-based chat ekranı. DM ve grup için tek render path —
 * `isGroup` true ise mesaj balonunun üstüne sender username prefix'i, üye sayısı subtitle.
 * Call button sadece DM'de (peerUserId dolu olduğunda) görünür.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
fun ChatScreen(
    accessToken: String,
    currentUserId: String,
    conversationId: String,
    displayName: String,
    isGroup: Boolean,
    realtime: RealtimeClient,
    onBack: () -> Unit,
    onOpenGroupDetail: (() -> Unit)? = null,
    onStartCall: ((peerUserId: String) -> Unit)? = null,
) {
    val scope = rememberCoroutineScope()
    val appContext = androidx.compose.ui.platform.LocalContext.current.applicationContext
    val api = remember(accessToken) { com.aykutcincik.mimir.Apis.messaging(accessToken) }

    val messages = remember { mutableStateListOf<MessageDto>() }
    val seenIds = remember { mutableSetOf<String>() }
    val foreground by MessageBox.foreground.collectAsState()

    fun markRead() {
        scope.launch {
            MessageBox.markRead(currentUserId, conversationId)
            api.markConversationRead(conversationId)
        }
    }

    /**
     * Bekleyenleri indirip sohbeti cihazdaki kayıttan yeniden yükler. Yerel depo
     * kullanılamıyorsa `false` döner ve eski yol (sunucudan listeleme) kullanılır.
     */
    suspend fun refreshLocal(): Boolean {
        if (!MessageBox.sync(appContext, accessToken, currentUserId)) return false
        val local = MessageBox.page(currentUserId, conversationId) ?: return false
        messages.clear()
        seenIds.clear()
        messages.addAll(local)
        seenIds.addAll(local.map { it.id })
        return true
    }
    val memberUsernames = remember { mutableStateMapOf<String, String>() }
    var peerUserId by remember { mutableStateOf<String?>(null) }  // DM için
    var encrypted by remember { mutableStateOf(false) }

    // Karşı taraf bilinmeden gönderilirse mesaj şifrelenemez; gerekirse burada beklenir.
    suspend fun resolvePeer(): String? {
        peerUserId?.let { return it }
        val detail = (api.getConversation(conversationId) as? ApiResult.Success)?.value ?: return null
        return detail.members.firstOrNull { it.userId != currentUserId }?.userId?.also { peerUserId = it }
    }

    /** Birebir sohbette şifreli içerik üretir ya da hata atar; yalnızca gruplar şimdilik düz gider. */
    suspend fun seal(plaintext: String): String {
        val knownDirect = E2ee.isKnownDirect(appContext, conversationId)
        if (SendPolicy.allowsPlaintext(isGroup, knownDirect)) return plaintext
        val peer = resolvePeer() ?: throw E2eeException("Sohbet bilgisi alınamadı, tekrar dene")
        return E2ee.encryptFor(peer, plaintext)
    }

    var input by remember { mutableStateOf("") }
    var sending by remember { mutableStateOf(false) }
    var initialLoading by remember { mutableStateOf(true) }
    var errorText by remember { mutableStateOf<String?>(null) }
    // Ayrı tutulur: errorText mesaj listesinin yerine geçer, gönderilemeyen mesaj sohbeti kapatmamalı.
    var sendError by remember { mutableStateOf<String?>(null) }
    var connected by remember { mutableStateOf(false) }
    var peerTyping by remember { mutableStateOf(false) }
    var peerOnline by remember { mutableStateOf(false) }
    var peerLastSeen by remember { mutableStateOf<String?>(null) }
    var typingResetJob by remember { mutableStateOf<Job?>(null) }
    var lastTypingSent by remember { mutableStateOf(false) }
    val listState = rememberLazyListState()

    var actionFor by remember { mutableStateOf<MessageDto?>(null) }
    var editingMessage by remember { mutableStateOf<MessageDto?>(null) }
    var editText by remember { mutableStateOf("") }
    var deletingMessage by remember { mutableStateOf<MessageDto?>(null) }

    LaunchedEffect(conversationId) {
        if (!isGroup) E2ee.rememberDirect(appContext, conversationId)
        // Conversation detail (members + DM peer presence info)
        scope.launch {
            when (val r = api.getConversation(conversationId)) {
                is ApiResult.Success -> {
                    memberUsernames.clear()
                    r.value.members.forEach { memberUsernames[it.userId] = it.username }
                    if (!isGroup) {
                        val other = r.value.members.firstOrNull { it.userId != currentUserId }
                        peerUserId = other?.userId
                        other?.userId?.let { encrypted = E2ee.canEncryptTo(it) }
                        // DM presence info — Friends API'den
                        if (peerUserId != null) {
                            val friendsApi = com.aykutcincik.mimir.Apis.friends(accessToken)
                            val list = friendsApi.listFriends()
                            if (list is ApiResult.Success) {
                                list.value.firstOrNull { it.userId == peerUserId }?.let {
                                    peerOnline = it.isOnline
                                    peerLastSeen = it.lastSeenAt
                                }
                            }
                        }
                    }
                }
                else -> { /* detail eksik olursa mesaj listesi yine çalışır */ }
            }
        }

        if (refreshLocal()) {
            markRead()
        } else when (val r = api.listMessages(conversationId, limit = 50)) {
            is ApiResult.Success -> {
                // Olm sırayla çözer: çözülmemiş mesajlar sayfanın gerisine uzanıyorsa
                // eskiler de çekilir, yoksa aradaki mesajlar bir daha açılamaz.
                var page = r.value
                val loaded = page.toMutableList()
                var rounds = 0
                while (page.size >= 50 && rounds++ < 10 && E2ee.isPending(loaded.first())) {
                    page = (api.listMessages(conversationId, before = loaded.first().createdAt, limit = 50)
                        as? ApiResult.Success)?.value ?: break
                    if (page.isEmpty()) break
                    loaded.addAll(0, page)
                }
                val readable = loaded.map { E2ee.reveal(it) }
                messages.clear()
                seenIds.clear()
                messages.addAll(readable)
                seenIds.addAll(readable.map { it.id })
                // Mark this convo read (single horizon, server-side LastReadAt)
                scope.launch { api.markConversationRead(conversationId) }
            }
            is ApiResult.Error -> errorText = "Mesajlar alınamadı (HTTP ${r.code})"
            is ApiResult.Failure -> errorText = "Bağlantı hatası: ${r.cause.message}"
        }
        initialLoading = false

        connected = realtime.isConnected

        realtime.events.collect { ev ->
            when (ev) {
                is RealtimeClient.RealtimeEvent.Connected -> connected = true
                is RealtimeClient.RealtimeEvent.Disconnected -> connected = false
                is RealtimeClient.RealtimeEvent.Received -> {
                    if (ev.msg.conversationId == conversationId && ev.msg.id !in seenIds) {
                        if (refreshLocal()) {
                            // Arka plandayken gelen mesaj okunmamış kalır ki bildirimi gösterilsin.
                            if (ev.msg.senderId != currentUserId && MessageBox.foreground.value) markRead()
                            return@collect
                        }
                        val m = E2ee.reveal(ev.msg)
                        if (!seenIds.add(m.id)) return@collect
                        messages.add(m)
                        if (m.senderId != currentUserId) {
                            scope.launch { api.markConversationRead(conversationId) }
                        }
                    }
                }
                is RealtimeClient.RealtimeEvent.Edited -> {
                    if (ev.event.conversationId == conversationId) {
                        if (refreshLocal()) return@collect
                        val idx = messages.indexOfFirst { it.id == ev.event.messageId }
                        if (idx >= 0) messages[idx] = messages[idx].copy(
                            content = E2ee.reveal(ev.event.content, messages[idx].senderId),
                            editedAt = ev.event.editedAt,
                        )
                    }
                }
                is RealtimeClient.RealtimeEvent.Deleted -> {
                    if (ev.event.conversationId == conversationId) {
                        if (refreshLocal()) return@collect
                        val idx = messages.indexOfFirst { it.id == ev.event.messageId }
                        if (idx >= 0) messages.removeAt(idx)
                        seenIds.remove(ev.event.messageId)
                    }
                }
                is RealtimeClient.RealtimeEvent.Typing -> {
                    if (ev.event.conversationId == conversationId &&
                        ev.event.fromUserId != currentUserId) {
                        peerTyping = ev.event.isTyping
                    }
                }
                is RealtimeClient.RealtimeEvent.Presence -> {
                    val pid = peerUserId
                    if (pid != null && ev.event.userId == pid) {
                        peerOnline = ev.event.online
                        if (ev.event.lastSeenAt != null) peerLastSeen = ev.event.lastSeenAt
                    }
                }
                is RealtimeClient.RealtimeEvent.MemberAdded -> {
                    if (ev.event.conversationId == conversationId) {
                        memberUsernames[ev.event.member.userId] = ev.event.member.username
                    }
                }
                is RealtimeClient.RealtimeEvent.MemberRemoved -> {
                    if (ev.event.conversationId == conversationId) {
                        memberUsernames.remove(ev.event.userId)
                    }
                }
                is RealtimeClient.RealtimeEvent.Renamed,
                is RealtimeClient.RealtimeEvent.ConversationRead -> {}
                is RealtimeClient.RealtimeEvent.Error -> {}
                is RealtimeClient.RealtimeEvent.IncomingCall,
                is RealtimeClient.RealtimeEvent.CallAnswered,
                is RealtimeClient.RealtimeEvent.IceCandidate,
                is RealtimeClient.RealtimeEvent.CallRejected,
                is RealtimeClient.RealtimeEvent.CallEnded -> {}
            }
        }
    }

    // Ekrana dönüldüğünde arka planda birikenler okunmuş sayılır.
    LaunchedEffect(foreground) {
        if (foreground && !initialLoading) markRead()
    }

    DisposableEffect(realtime) {
        onDispose {
            scope.launch {
                if (lastTypingSent) realtime.sendTyping(conversationId, false)
            }
        }
    }

    LaunchedEffect(messages.size) {
        if (messages.isNotEmpty()) listState.animateScrollToItem(messages.size - 1)
    }

    fun handleInputChange(newValue: String) {
        input = newValue
        sendError = null
        val nonEmpty = newValue.isNotBlank()
        if (nonEmpty && !lastTypingSent) {
            scope.launch { realtime.sendTyping(conversationId, true) }
            lastTypingSent = true
        }
        typingResetJob?.cancel()
        typingResetJob = scope.launch {
            delay(TYPING_PAUSE_MS)
            if (lastTypingSent) {
                realtime.sendTyping(conversationId, false)
                lastTypingSent = false
            }
        }
    }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (isGroup) {
                            Box(
                                modifier = Modifier
                                    .size(36.dp)
                                    .clip(androidx.compose.foundation.shape.CircleShape)
                                    .background(MaterialTheme.colorScheme.secondaryContainer),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    Icons.Default.Group,
                                    contentDescription = null,
                                    tint = MaterialTheme.colorScheme.onSecondaryContainer,
                                    modifier = Modifier.size(22.dp),
                                )
                            }
                        } else {
                            MimirAvatar(username = displayName, size = 36.dp, online = peerOnline)
                        }
                        Spacer(Modifier.size(10.dp))
                        Column {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(
                                    text = if (isGroup) displayName else "@$displayName",
                                    style = MaterialTheme.typography.titleMedium,
                                )
                                if (encrypted) {
                                    Spacer(Modifier.size(4.dp))
                                    Icon(
                                        Icons.Filled.Lock,
                                        contentDescription = "Uçtan uca şifreli",
                                        tint = MaterialTheme.colorScheme.primary,
                                        modifier = Modifier.size(14.dp),
                                    )
                                }
                            }
                            val statusLine = when {
                                !connected -> "bağlanıyor…"
                                peerTyping && !isGroup -> "yazıyor…"
                                peerTyping && isGroup -> "biri yazıyor…"
                                isGroup -> "${memberUsernames.size} üye · uçtan uca şifreli değil"
                                peerOnline -> "çevrimiçi"
                                else -> "son görülme: ${com.aykutcincik.mimir.util.PresenceFormat.lastSeenLabel(peerLastSeen)}"
                            }
                            Text(
                                text = statusLine,
                                style = MaterialTheme.typography.labelSmall,
                                color = if (peerOnline || peerTyping) MaterialTheme.colorScheme.primary
                                else MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Geri")
                    }
                },
                actions = {
                    if (isGroup && onOpenGroupDetail != null) {
                        IconButton(onClick = onOpenGroupDetail) {
                            Icon(Icons.Filled.Info, contentDescription = "Grup bilgisi")
                        }
                    }
                    val pid = peerUserId
                    if (!isGroup && pid != null && onStartCall != null) {
                        IconButton(onClick = { onStartCall(pid) }) {
                            Icon(
                                Icons.Filled.Call,
                                contentDescription = "Sesli ara",
                                tint = MaterialTheme.colorScheme.primary,
                            )
                        }
                    }
                },
                colors = TopAppBarDefaults.centerAlignedTopAppBarColors(
                    containerColor = MaterialTheme.colorScheme.background,
                ),
            )
        },
    ) { padding ->
        Column(modifier = Modifier.fillMaxSize().padding(padding)) {
            if (initialLoading) {
                Box(modifier = Modifier.fillMaxSize().weight(1f), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator()
                }
            } else if (errorText != null) {
                Text(
                    text = errorText!!,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.padding(16.dp),
                )
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize().weight(1f).padding(horizontal = 8.dp),
                    state = listState,
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    items(messages, key = { it.id }) { m ->
                        MessageBubble(
                            m = m,
                            isMine = m.senderId == currentUserId,
                            isGroup = isGroup,
                            senderUsername = memberUsernames[m.senderId],
                            menuOpen = actionFor?.id == m.id,
                            onLongPress = {
                                if (m.senderId == currentUserId && m.content != E2ee.UNREADABLE) actionFor = m
                            },
                            onDismissMenu = { actionFor = null },
                            onEdit = {
                                editingMessage = m
                                editText = m.content
                                sendError = null
                                actionFor = null
                            },
                            onDelete = {
                                deletingMessage = m
                                actionFor = null
                            },
                        )
                    }
                }
            }

            if (editingMessage == null) sendError?.let { SendErrorText(it) }
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                OutlinedTextField(
                    value = input,
                    onValueChange = ::handleInputChange,
                    placeholder = { Text("Mesaj yaz…") },
                    keyboardOptions = KeyboardOptions.Default,
                    modifier = Modifier.weight(1f),
                    enabled = !sending,
                    maxLines = 4,
                    shape = MaterialTheme.shapes.extraLarge,
                )
                Spacer(Modifier.size(10.dp))
                FilledIconButton(
                    onClick = {
                        val content = input.trim()
                        if (content.isBlank() || sending) return@FilledIconButton
                        sending = true
                        sendError = null
                        scope.launch {
                            val wire = try {
                                seal(content)
                            } catch (e: E2eeException) {
                                sendError = e.message
                                sending = false
                                return@launch
                            }
                            when (val r = api.sendMessage(conversationId, wire)) {
                                is ApiResult.Success -> {
                                    // Gönderilen mesaj da cihaza kaydedilir; sunucudaki kopya alındıyla silinir.
                                    if (!refreshLocal() && seenIds.add(r.value.id)) {
                                        messages.add(r.value.copy(content = content))
                                    }
                                    input = ""
                                    if (lastTypingSent) {
                                        realtime.sendTyping(conversationId, false)
                                        lastTypingSent = false
                                    }
                                }
                                is ApiResult.Error -> sendError = "Gönderilemedi (HTTP ${r.code})"
                                is ApiResult.Failure -> sendError = "Bağlantı hatası: ${r.cause.message}"
                            }
                            sending = false
                        }
                    },
                    enabled = !sending && input.isNotBlank(),
                    colors = IconButtonDefaults.filledIconButtonColors(
                        containerColor = MaterialTheme.colorScheme.primary,
                        contentColor = MaterialTheme.colorScheme.onPrimary,
                    ),
                    modifier = Modifier.size(48.dp),
                ) {
                    if (sending) CircularProgressIndicator(modifier = Modifier.size(20.dp), color = MaterialTheme.colorScheme.onPrimary)
                    else Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Gönder")
                }
            }
        }
    }

    // Edit dialog
    val editing = editingMessage
    if (editing != null) {
        AlertDialog(
            onDismissRequest = { editingMessage = null },
            title = { Text("Mesajı düzenle") },
            text = {
                Column {
                    OutlinedTextField(
                        value = editText,
                        onValueChange = { editText = it; sendError = null },
                        modifier = Modifier.fillMaxWidth(),
                        maxLines = 6,
                    )
                    sendError?.let { SendErrorText(it) }
                }
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        val content = editText.trim()
                        if (content.isBlank() || content == editing.content) {
                            editingMessage = null; return@TextButton
                        }
                        scope.launch {
                            val wire = try {
                                seal(content)
                            } catch (e: E2eeException) {
                                sendError = e.message
                                return@launch
                            }
                            when (val r = api.editMessage(editing.id, conversationId, wire)) {
                                is ApiResult.Success -> {
                                    MessageBox.editLocal(currentUserId, editing.id, content, java.time.Instant.now().toString())
                                    val idx = messages.indexOfFirst { it.id == editing.id }
                                    if (idx >= 0) messages[idx] = messages[idx].copy(
                                        content = content,
                                        editedAt = java.time.Instant.now().toString(),
                                    )
                                    editingMessage = null
                                }
                                is ApiResult.Error -> sendError = "Düzenleme başarısız (HTTP ${r.code})"
                                is ApiResult.Failure -> sendError = "Bağlantı hatası: ${r.cause.message}"
                            }
                        }
                    },
                ) { Text("Kaydet") }
            },
            dismissButton = {
                TextButton(onClick = { editingMessage = null }) { Text("İptal") }
            },
        )
    }

    // Delete onay
    val deleting = deletingMessage
    if (deleting != null) {
        AlertDialog(
            onDismissRequest = { deletingMessage = null },
            title = { Text("Mesajı sil") },
            text = { Text("Bu mesajı silmek istediğine emin misin? Geri alınamaz.") },
            confirmButton = {
                TextButton(
                    onClick = {
                        scope.launch {
                            when (val r = api.deleteMessage(deleting.id, conversationId)) {
                                is ApiResult.Success -> {
                                    MessageBox.deleteLocal(currentUserId, deleting.id)
                                    messages.removeAll { it.id == deleting.id }
                                    seenIds.remove(deleting.id)
                                    deletingMessage = null
                                }
                                is ApiResult.Error -> errorText = "Silme başarısız (HTTP ${r.code})"
                                is ApiResult.Failure -> errorText = "Bağlantı hatası: ${r.cause.message}"
                            }
                        }
                    },
                ) { Text("Sil") }
            },
            dismissButton = {
                TextButton(onClick = { deletingMessage = null }) { Text("İptal") }
            },
        )
    }
}

@Composable
private fun SendErrorText(text: String) {
    Text(
        text = text,
        color = MaterialTheme.colorScheme.error,
        style = MaterialTheme.typography.bodySmall,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
    )
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun MessageBubble(
    m: MessageDto,
    isMine: Boolean,
    isGroup: Boolean,
    senderUsername: String?,
    menuOpen: Boolean,
    onLongPress: () -> Unit,
    onDismissMenu: () -> Unit,
    onEdit: () -> Unit,
    onDelete: () -> Unit,
) {
    val bg = if (isMine) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceVariant
    val fg = if (isMine) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurfaceVariant
    val align = if (isMine) Alignment.End else Alignment.Start
    val shape = RoundedCornerShape(
        topStart = 16.dp, topEnd = 16.dp,
        bottomStart = if (isMine) 16.dp else 4.dp,
        bottomEnd = if (isMine) 4.dp else 16.dp,
    )
    Column(modifier = Modifier.fillMaxWidth(), horizontalAlignment = align) {
        Box {
            Box(
                modifier = Modifier
                    .widthIn(max = 280.dp)
                    .clip(shape)
                    .background(bg)
                    .combinedClickable(
                        onClick = {},
                        onLongClick = onLongPress,
                    )
                    .padding(horizontal = 12.dp, vertical = 8.dp),
            ) {
                Column {
                    if (isGroup && !isMine && senderUsername != null) {
                        Text(
                            text = "@$senderUsername",
                            style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
                            color = MaterialTheme.colorScheme.primary,
                        )
                    }
                    Text(
                        text = m.content,
                        color = fg,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    if (m.editedAt != null) {
                        Text(
                            text = "düzenlendi",
                            style = MaterialTheme.typography.labelSmall.copy(fontStyle = FontStyle.Italic),
                            color = fg.copy(alpha = 0.7f),
                        )
                    }
                }
            }
            if (isMine) {
                DropdownMenu(expanded = menuOpen, onDismissRequest = onDismissMenu) {
                    DropdownMenuItem(text = { Text("Düzenle") }, onClick = onEdit)
                    DropdownMenuItem(text = { Text("Sil") }, onClick = onDelete)
                }
            }
        }
    }
}
