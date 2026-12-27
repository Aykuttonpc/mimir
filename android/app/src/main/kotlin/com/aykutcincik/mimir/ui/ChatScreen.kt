package com.aykutcincik.mimir.ui

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Photo
import androidx.compose.material3.AlertDialog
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
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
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
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.crypto.E2ee
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.crypto.MessageBox
import com.aykutcincik.mimir.crypto.PhotoBox
import com.aykutcincik.mimir.crypto.ffi.BodyKind
import com.aykutcincik.mimir.crypto.ffi.GroupSecurityView
import com.aykutcincik.mimir.crypto.ffi.PeerTrust
import com.aykutcincik.mimir.crypto.ffi.bodyKind
import com.aykutcincik.mimir.crypto.ffi.bodyPreview
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.MessageDto
import com.aykutcincik.mimir.realtime.RealtimeClient
import com.aykutcincik.mimir.ui.components.MimirAvatar
import com.aykutcincik.mimir.ui.components.SecurityBanner
import com.aykutcincik.mimir.ui.components.mimirFieldColors
import com.aykutcincik.mimir.util.PresenceFormat
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val PAGE = 500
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
    onOpenSecurity: ((peerUserId: String) -> Unit)? = null,
    onOpenRoom: ((title: String, pomodoro: Boolean, plan: Boolean) -> Unit)? = null,
    onOpenGroupSecurity: ((title: String, encrypt: Boolean) -> Unit)? = null,
) {
    val scope = rememberCoroutineScope()
    val appContext = androidx.compose.ui.platform.LocalContext.current.applicationContext
    val api = remember(accessToken) { com.aykutcincik.mimir.Apis.messaging(accessToken) }

    val messages = remember { mutableStateListOf<MessageDto>() }
    val foreground by MessageBox.foreground.collectAsState()

    fun markRead() {
        scope.launch {
            MessageBox.markRead(currentUserId, conversationId)
            api.markConversationRead(conversationId)
        }
    }

    val memberUsernames = remember { mutableStateMapOf<String, String>() }
    var peerUserId by remember { mutableStateOf<String?>(null) }  // DM için
    var groupName by remember { mutableStateOf(displayName) }
    var pomodoro by remember { mutableStateOf<Boolean?>(null) }
    var trust by remember { mutableStateOf<PeerTrust?>(null) }
    val blocked by MessageBox.blocked.collectAsState()
    var errorText by remember { mutableStateOf<String?>(null) }
    var encrypted by remember { mutableStateOf(isGroup && E2ee.isGroupEncrypted(conversationId)) }
    var guard by remember { mutableStateOf<GroupSecurityView?>(null) }

    /** Ağ yokken son bilinen durum kalır. */
    suspend fun checkGroup() {
        if (!isGroup) return
        try {
            guard = MessageBox.withGroups { it.security(conversationId) }
        } catch (_: E2eeException) {
            // Şifreli olduğu yine de cihazdaki kayıttan bilinir.
        }
        encrypted = E2ee.isGroupEncrypted(conversationId)
    }

    var shown by remember { mutableStateOf(PAGE) }
    var hasOlder by remember { mutableStateOf(false) }

    /** Cihazdaki son mesajlar; fazladan istenen satır yalnızca daha eskisi olduğunu söyler. */
    suspend fun readLocal(): List<MessageDto>? {
        val rows = MessageBox.page(currentUserId, conversationId, shown + 1) ?: return null
        hasOlder = rows.size > shown
        return rows.takeLast(shown)
    }

    /** Bekleyenleri indirir ve sohbeti cihazdaki kayıttan yükler; bağlantı yoksa eldeki gösterilir. */
    suspend fun refreshLocal() {
        MessageBox.sync(appContext, accessToken, currentUserId)
        val local = readLocal()
        errorText = if (local == null) "Bu cihazda şifreleme hazır değil. Uygulamayı yeniden aç." else null
        messages.clear()
        messages.addAll(local.orEmpty())
        if (isGroup) {
            encrypted = E2ee.isGroupEncrypted(conversationId)
            if (groupUnsettled(encrypted, guard) || blocked.isNotEmpty()) checkGroup()
        }
    }

    suspend fun refreshTrust() {
        val peer = peerUserId ?: return
        trust = try {
            E2ee.trustOf(peer)
        } catch (_: E2eeException) {
            trust
        }
    }
    // Karşı taraf bilinmeden gönderilirse mesaj şifrelenemez; gerekirse burada beklenir.
    suspend fun resolvePeer(): String? {
        peerUserId?.let { return it }
        val detail = (api.getConversation(conversationId) as? ApiResult.Success)?.value ?: return null
        return detail.members.firstOrNull { it.userId != currentUserId }?.userId?.also { peerUserId = it }
    }

    var input by remember { mutableStateOf("") }
    var sending by remember { mutableStateOf(false) }
    // Yeniden denemede aynı kimlik kullanılır; yanıtı kaybolan gönderim iki kez iletilmez.
    var attempt by remember { mutableStateOf<Pair<String, String>?>(null) }
    var initialLoading by remember { mutableStateOf(true) }
    // Ayrı tutulur: errorText mesaj listesinin yerine geçer, gönderilemeyen mesaj sohbeti kapatmamalı.
    var sendError by remember { mutableStateOf<String?>(null) }
    var connected by remember { mutableStateOf(false) }
    var peerTyping by remember { mutableStateOf(false) }
    var peerOnline by remember { mutableStateOf(false) }
    var peerLastSeen by remember { mutableStateOf<String?>(null) }
    // Yanıt gelmeden "uzun zaman önce" yazmak yanlış bilgi olurdu.
    var presenceKnown by remember { mutableStateOf(false) }
    var typingResetJob by remember { mutableStateOf<Job?>(null) }
    var lastTypingSent by remember { mutableStateOf(false) }
    val listState = rememberLazyListState()
    val clipboard = LocalClipboardManager.current

    var actionFor by remember { mutableStateOf<MessageDto?>(null) }
    var editingMessage by remember { mutableStateOf<MessageDto?>(null) }
    var editText by remember { mutableStateOf("") }
    var deletingMessage by remember { mutableStateOf<MessageDto?>(null) }

    var pickedPhoto by remember { mutableStateOf<Uri?>(null) }
    val photoPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { pickedPhoto = it }

    LaunchedEffect(conversationId) {
        // Conversation detail (members + DM peer presence info)
        scope.launch {
            when (val r = api.getConversation(conversationId)) {
                is ApiResult.Success -> {
                    memberUsernames.clear()
                    r.value.members.forEach { memberUsernames[it.userId] = it.username }
                    r.value.name?.let { groupName = it }
                    pomodoro = r.value.pomodoro
                    if (!isGroup) {
                        val other = r.value.members.firstOrNull { it.userId != currentUserId }
                        peerUserId = other?.userId
                        other?.userId?.let { peer ->
                            try {
                                E2ee.rememberDirect(conversationId, peer)
                            } catch (e: E2eeException) {
                                sendError = e.message
                            }
                            refreshTrust()
                        }
                        // DM presence info — Friends API'den
                        if (peerUserId != null) {
                            val friendsApi = com.aykutcincik.mimir.Apis.friends(accessToken)
                            val list = friendsApi.listFriends()
                            if (list is ApiResult.Success) {
                                presenceKnown = true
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

        // Kayıtlı mesajlar ağ beklenmeden görünür.
        readLocal()?.takeIf { it.isNotEmpty() }?.let {
            messages.addAll(it)
            initialLoading = false
        }
        refreshLocal()
        if (MessageBox.foreground.value) markRead()
        initialLoading = false

        connected = realtime.isConnected

        realtime.events.collect { ev ->
            when (ev) {
                is RealtimeClient.RealtimeEvent.Connected -> {
                    connected = true
                    guard = null
                    refreshLocal()
                    refreshTrust()
                }
                is RealtimeClient.RealtimeEvent.GroupKeysChanged ->
                    if (ev.event.conversationId == conversationId) {
                        refreshLocal()
                        checkGroup()
                    }
                // Onay bekleyen kendi cihazı gruba yazmayı durdurur; uyarı hemen değişsin.
                is RealtimeClient.RealtimeEvent.DevicesChanged -> checkGroup()
                is RealtimeClient.RealtimeEvent.Disconnected -> connected = false
                is RealtimeClient.RealtimeEvent.Received -> {
                    if (ev.msg.conversationId == conversationId) {
                        refreshLocal()
                        // Arka plandayken gelen mesaj okunmamış kalır ki bildirimi gösterilsin.
                        if (ev.msg.senderId != currentUserId && MessageBox.foreground.value) markRead()
                    }
                }
                is RealtimeClient.RealtimeEvent.Edited ->
                    if (ev.event.conversationId == conversationId) refreshLocal()
                is RealtimeClient.RealtimeEvent.Deleted ->
                    if (ev.event.conversationId == conversationId) refreshLocal()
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
                        presenceKnown = true
                        if (ev.event.lastSeenAt != null) peerLastSeen = ev.event.lastSeenAt
                    }
                }
                is RealtimeClient.RealtimeEvent.MemberAdded -> {
                    if (ev.event.conversationId == conversationId) {
                        memberUsernames[ev.event.member.userId] = ev.event.member.username
                        checkGroup()
                    }
                }
                is RealtimeClient.RealtimeEvent.MemberRemoved -> {
                    if (ev.event.conversationId == conversationId) {
                        memberUsernames.remove(ev.event.userId)
                        if (ev.event.userId != currentUserId) checkGroup()
                    }
                }
                is RealtimeClient.RealtimeEvent.FriendCodeRedeemed,
                is RealtimeClient.RealtimeEvent.Renamed,
                is RealtimeClient.RealtimeEvent.ConversationRead -> {}
                is RealtimeClient.RealtimeEvent.Error -> {}
                is RealtimeClient.RealtimeEvent.IncomingCall,
                is RealtimeClient.RealtimeEvent.CallAnswered,
                is RealtimeClient.RealtimeEvent.IceCandidate,
                is RealtimeClient.RealtimeEvent.CallRejected,
                is RealtimeClient.RealtimeEvent.CallEnded,
                is RealtimeClient.RealtimeEvent.Room,
                is RealtimeClient.RealtimeEvent.CallHandled -> {}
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

    // Eski mesajlar başa eklenince sona kaydırılmaz.
    LaunchedEffect(messages.lastOrNull()?.id) {
        if (messages.isNotEmpty()) listState.animateScrollToItem(messages.size - if (hasOlder) 0 else 1)
    }

    fun showOlder() {
        scope.launch {
            shown += PAGE
            val before = messages.size
            val rows = readLocal() ?: return@launch
            messages.clear()
            messages.addAll(rows)
            listState.scrollToItem((rows.size - before).coerceAtLeast(0))
        }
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

    val security = groupTrust(encrypted, guard, currentUserId)
    Scaffold(
        topBar = {
            // Hazır çubuğun boyu sabit; büyük yazıda "şifreli değil" uyarısı kesilirdi.
            Surface(color = MaterialTheme.colorScheme.background) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .windowInsetsPadding(TopAppBarDefaults.windowInsets)
                        .heightIn(min = 64.dp)
                        .padding(horizontal = 4.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Geri")
                    }
                    Row(
                        modifier = Modifier.weight(1f).padding(horizontal = 4.dp),
                        horizontalArrangement = Arrangement.Center,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (isGroup) {
                            if (pomodoro == true) WellIcon(size = 36.dp)
                            else MimirAvatar(username = displayName, size = 36.dp, group = true)
                        } else {
                            MimirAvatar(username = displayName, size = 36.dp, online = peerOnline)
                        }
                        Spacer(Modifier.size(10.dp))
                        Column {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(
                                    text = if (isGroup) groupName else "@$displayName",
                                    style = MaterialTheme.typography.titleMedium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f, fill = false),
                                )
                                if (isGroup && security.locked) {
                                    Spacer(Modifier.size(4.dp))
                                    Icon(
                                        Icons.Filled.Lock,
                                        contentDescription = "Uçtan uca şifreli, ayrıntıyı göster",
                                        tint = MaterialTheme.colorScheme.tertiary,
                                        modifier = Modifier
                                            .clickable { onOpenGroupSecurity?.invoke(groupName, false) }
                                            .padding(4.dp)
                                            .size(16.dp),
                                    )
                                }
                                val peer = peerUserId
                                if (peer != null && (trust == PeerTrust.TRUSTED || trust == PeerTrust.NEW_DEVICE)) {
                                    Spacer(Modifier.size(4.dp))
                                    Icon(
                                        Icons.Filled.Lock,
                                        contentDescription = "Uçtan uca şifreli, güvenlik kodunu göster",
                                        tint = MaterialTheme.colorScheme.tertiary,
                                        modifier = Modifier
                                            .clickable { onOpenSecurity?.invoke(peer) }
                                            .padding(4.dp)
                                            .size(16.dp),
                                    )
                                }
                            }
                            val statusLine = when {
                                !connected -> "bağlanıyor…"
                                peerTyping && !isGroup -> "yazıyor…"
                                peerTyping && isGroup -> "biri yazıyor…"
                                isGroup -> if (memberUsernames.isEmpty()) security.text
                                    else "${security.text} · ${memberUsernames.size} üye"
                                peerOnline -> "çevrimiçi"
                                !presenceKnown -> ""
                                else -> "son görülme: ${PresenceFormat.lastSeenLabel(peerLastSeen)}"
                            }
                            Text(
                                text = statusLine,
                                style = MaterialTheme.typography.labelSmall,
                                color = if (peerOnline || peerTyping) MaterialTheme.colorScheme.tertiary
                                else MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                    val isRoom = pomodoro
                    if (isGroup && isRoom == false && onOpenRoom != null) {
                        IconButton(onClick = { onOpenRoom(groupName, false, false) }) {
                            Icon(Icons.Filled.Call, contentDescription = "Grup araması", tint = MaterialTheme.colorScheme.primary)
                        }
                    }
                    if (isGroup && onOpenGroupDetail != null) {
                        IconButton(onClick = onOpenGroupDetail) {
                            Icon(Icons.Filled.Info, contentDescription = "Grup bilgisi", tint = MaterialTheme.colorScheme.onSurfaceVariant)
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
                }
            }
        },
    ) { padding ->
        Column(modifier = Modifier.fillMaxSize().padding(padding)) {
            if (pomodoro == true && onOpenRoom != null) {
                RoomTabs(onRoom = { onOpenRoom(groupName, true, false) }, onPlan = { onOpenRoom(groupName, true, true) })
            }
            security.banner?.takeIf { isGroup }?.let { text ->
                val encrypts = security.offersEncryption
                SecurityBanner(
                    text,
                    action = if (encrypts) "Şifrelemeyi aç" else "İncele",
                    onClick = { onOpenGroupSecurity?.invoke(groupName, encrypts) },
                )
            }
            val peer = peerUserId
            if (peer != null && (peer in blocked || trust == PeerTrust.IDENTITY_CHANGED)) {
                SecurityBanner(
                    text = if (trust == PeerTrust.IDENTITY_CHANGED) {
                        "@$displayName için güvenlik kodu değişti. Onaylayana kadar mesajlaşma durduruldu."
                    } else {
                        "@$displayName yeni bir cihazdan yazıyor. Mesajları onayını bekliyor."
                    },
                    action = "İncele",
                    onClick = { onOpenSecurity?.invoke(peer) },
                )
            }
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
                    modifier = Modifier.fillMaxSize().weight(1f).padding(horizontal = 16.dp),
                    state = listState,
                    contentPadding = PaddingValues(vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    if (hasOlder) {
                        item(key = "older") {
                            TextButton(onClick = ::showOlder, modifier = Modifier.fillMaxWidth()) { Text("Daha eski mesajlar") }
                        }
                    }
                    items(messages, key = { it.id }) { m ->
                        if (m.id.startsWith("notice:")) {
                            GroupNoticeRow(m.content)
                            return@items
                        }
                        MessageBubble(
                            m = m,
                            accessToken = accessToken,
                            currentUserId = currentUserId,
                            isMine = m.senderId == currentUserId,
                            isGroup = isGroup,
                            senderUsername = memberUsernames[m.senderId],
                            menuOpen = actionFor?.id == m.id,
                            onLongPress = {
                                val copyable = bodyKind(m.content) is BodyKind.Text
                                if (m.content != E2ee.UNREADABLE && (m.senderId == currentUserId || copyable)) actionFor = m
                            },
                            onDismissMenu = { actionFor = null },
                            onCopy = {
                                clipboard.setText(AnnotatedString(bodyPreview(m.content)))
                                actionFor = null
                            },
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
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(
                    onClick = {
                        photoPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                    },
                    enabled = !sending,
                ) {
                    Icon(Icons.Filled.Photo, contentDescription = "Fotoğraf gönder", tint = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                OutlinedTextField(
                    value = input,
                    onValueChange = ::handleInputChange,
                    placeholder = { Text("Mesaj yaz…") },
                    keyboardOptions = KeyboardOptions.Default,
                    modifier = Modifier.weight(1f),
                    enabled = !sending,
                    maxLines = 4,
                    shape = MaterialTheme.shapes.large,
                    colors = mimirFieldColors(),
                )
                Spacer(Modifier.size(8.dp))
                FilledIconButton(
                    onClick = {
                        val content = input.trim()
                        if (content.isBlank() || sending) return@FilledIconButton
                        sending = true
                        sendError = null
                        scope.launch {
                            val id = attempt?.takeIf { it.first == content }?.second
                                ?: java.util.UUID.randomUUID().toString()
                            attempt = content to id
                            try {
                                MessageBox.send(
                                    accessToken, currentUserId, conversationId,
                                    if (isGroup) null else resolvePeer(), isGroup, id, content,
                                )
                                attempt = null
                                input = ""
                                messages.clear()
                                messages.addAll(readLocal().orEmpty())
                                if (lastTypingSent) {
                                    realtime.sendTyping(conversationId, false)
                                    lastTypingSent = false
                                }
                                if (isGroup && groupUnsettled(encrypted, guard)) checkGroup()
                            } catch (e: E2eeException) {
                                sendError = e.message
                                refreshTrust()
                                checkGroup()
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

    pickedPhoto?.let { uri ->
        PhotoDraftDialog(
            uri = uri,
            title = if (isGroup) groupName else "@$displayName",
            send = { draft ->
                try {
                    PhotoBox.send(
                        accessToken, currentUserId, conversationId, if (isGroup) null else resolvePeer(), isGroup, draft,
                    )
                } catch (e: E2eeException) {
                    refreshTrust()
                    throw e
                }
                messages.clear()
                messages.addAll(readLocal().orEmpty())
            },
            onClose = { pickedPhoto = null },
        )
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
                        colors = mimirFieldColors(),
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
                            try {
                                MessageBox.edit(
                                    accessToken, currentUserId, editing,
                                    if (isGroup) null else resolvePeer(), isGroup, content,
                                )
                                messages.clear()
                                messages.addAll(readLocal().orEmpty())
                                editingMessage = null
                            } catch (e: E2eeException) {
                                sendError = e.message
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
                            deletingMessage = null
                            try {
                                MessageBox.delete(accessToken, currentUserId, deleting)
                                messages.removeAll { it.id == deleting.id }
                            } catch (e: E2eeException) {
                                sendError = e.message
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

/** Üyelik ve anahtar değişikliği; sunucudan değil, doğrulanmış grup kaydından gelir. */
@Composable
private fun GroupNoticeRow(text: String) {
    Text(
        text = text,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall,
        textAlign = TextAlign.Center,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 6.dp),
    )
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun MessageBubble(
    m: MessageDto,
    accessToken: String,
    currentUserId: String,
    isMine: Boolean,
    isGroup: Boolean,
    senderUsername: String?,
    menuOpen: Boolean,
    onLongPress: () -> Unit,
    onDismissMenu: () -> Unit,
    onCopy: () -> Unit,
    onEdit: () -> Unit,
    onDelete: () -> Unit,
) {
    val kind = remember(m.content) { bodyKind(m.content) }
    val bg = if (isMine) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceVariant
    val fg = if (isMine) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurface
    val align = if (isMine) Alignment.End else Alignment.Start
    val shape = RoundedCornerShape(
        topStart = 14.dp, topEnd = 14.dp,
        bottomStart = if (isMine) 14.dp else 4.dp,
        bottomEnd = if (isMine) 4.dp else 14.dp,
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
                    .padding(if (kind is BodyKind.Photo) PaddingValues(4.dp) else PaddingValues(horizontal = 12.dp, vertical = 8.dp)),
            ) {
                Column {
                    if (isGroup && !isMine && senderUsername != null) {
                        Text(
                            text = "@$senderUsername",
                            style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                            color = MaterialTheme.colorScheme.secondary,
                        )
                    }
                    if (kind is BodyKind.Photo) {
                        PhotoBubble(accessToken, currentUserId, m.id, kind.note, isMine, onLongPress)
                    } else {
                        Text(
                            text = remember(m.content) { bodyPreview(m.content) },
                            color = fg,
                            style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                    Text(
                        text = remember(m.createdAt, m.editedAt) {
                            PresenceFormat.messageTime(m.createdAt) + if (m.editedAt != null) " · düzenlendi" else ""
                        },
                        style = MaterialTheme.typography.labelSmall,
                        color = if (isMine) fg else MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.align(Alignment.End),
                    )
                }
            }
            DropdownMenu(expanded = menuOpen, onDismissRequest = onDismissMenu) {
                if (kind is BodyKind.Text) DropdownMenuItem(text = { Text("Kopyala") }, onClick = onCopy)
                if (isMine && kind is BodyKind.Text) DropdownMenuItem(text = { Text("Düzenle") }, onClick = onEdit)
                if (isMine) DropdownMenuItem(text = { Text("Sil") }, onClick = onDelete)
            }
        }
    }
}
