package com.aykutcincik.mimir.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Logout
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.GroupAdd
import androidx.compose.material.icons.filled.PersonRemove
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.crypto.E2ee
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.crypto.MessageBox
import com.aykutcincik.mimir.crypto.NeedsApprovalException
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.ConversationDetailDto
import com.aykutcincik.mimir.data.ConversationMemberDto
import com.aykutcincik.mimir.data.FriendDto
import com.aykutcincik.mimir.ui.components.MimirAvatar
import com.aykutcincik.mimir.ui.components.WellPicture
import com.aykutcincik.mimir.ui.components.mimirFieldColors
import kotlinx.coroutines.launch

/**
 * Sprint #14: Grup detayı — üye listesi, ad düzenleme, üye ekle/çıkar, gruptan ayrıl.
 * Sadece grup conversation'lar için açılır. Admin/Owner ek aksiyonlara sahip.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GroupDetailScreen(
    accessToken: String,
    currentUserId: String,
    conversationId: String,
    onBack: () -> Unit,
    onLeft: () -> Unit,
    onOpenSecurity: ((title: String) -> Unit)? = null,
    onReview: ((userId: String, username: String) -> Unit)? = null,
) {
    val scope = rememberCoroutineScope()
    val msgApi = remember(accessToken) { Apis.messaging(accessToken) }
    val friendsApi = remember(accessToken) { Apis.friends(accessToken) }

    var detail by remember { mutableStateOf<ConversationDetailDto?>(null) }
    var loading by remember { mutableStateOf(true) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var renameOpen by remember { mutableStateOf(false) }
    var renameText by remember { mutableStateOf("") }
    var addOpen by remember { mutableStateOf(false) }
    var leaveConfirm by remember { mutableStateOf(false) }
    var deleteConfirm by remember { mutableStateOf(false) }
    var removeConfirm by remember { mutableStateOf<ConversationMemberDto?>(null) }

    suspend fun reload() {
        loading = true
        when (val r = msgApi.getConversation(conversationId)) {
            is ApiResult.Success -> { detail = r.value; errorText = null }
            is ApiResult.Error -> errorText = "Detay alınamadı (HTTP ${r.code})"
            is ApiResult.Failure -> errorText = "Bağlantı hatası: ${r.cause.message}"
        }
        loading = false
    }

    fun decide(done: suspend () -> Unit, onApproval: suspend () -> Unit = {}, work: suspend () -> Unit) {
        scope.launch {
            try {
                work()
                done()
            } catch (e: NeedsApprovalException) {
                errorText = e.message
                onApproval()
            } catch (e: E2eeException) {
                errorText = e.message
            }
        }
    }

    /** Onay bekleyen, eklenecek kişi değil gruptaki biri de olabilir. */
    suspend fun review(friend: FriendDto) {
        val waiting = try {
            E2ee.security(friend.userId).devices.any { !it.trusted }
        } catch (_: E2eeException) {
            false
        }
        if (waiting) onReview?.invoke(friend.userId, friend.username)
        else onOpenSecurity?.invoke(detail?.name ?: "Grup")
    }

    LaunchedEffect(conversationId) { reload() }

    val myRole = detail?.members?.firstOrNull { it.userId == currentUserId }?.role
    val isAdmin = myRole == "Owner" || myRole == "Admin"

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text("Grup bilgisi", style = MaterialTheme.typography.titleMedium) },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Geri")
                    }
                },
                colors = TopAppBarDefaults.centerAlignedTopAppBarColors(
                    containerColor = MaterialTheme.colorScheme.background,
                ),
            )
        },
    ) { padding ->
        if (loading) {
            Box(modifier = Modifier.fillMaxSize().padding(padding), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
            return@Scaffold
        }
        val d = detail ?: return@Scaffold

        Column(modifier = Modifier.fillMaxSize().padding(padding)) {
            if (errorText != null) {
                Text(errorText!!, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp))
            }
            // Header — group avatar + name
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 24.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                if (d.pomodoro) WellPicture(size = 120.dp)
                else MimirAvatar(username = d.name ?: "?", size = 96.dp, group = true)
                Spacer(Modifier.size(12.dp))
                Row(
                    modifier = Modifier.padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    // Düğmenin eşi kadar boşluk; ad resmin tam altında ortalanır.
                    if (isAdmin) Spacer(Modifier.size(48.dp))
                    Text(
                        text = d.name ?: "(adsız grup)",
                        style = MaterialTheme.typography.headlineSmall,
                        textAlign = TextAlign.Center,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (isAdmin) {
                        IconButton(onClick = {
                            renameText = d.name ?: ""
                            renameOpen = true
                        }) {
                            Icon(Icons.Default.Edit, contentDescription = "Adı düzenle")
                        }
                    }
                }
                Text(
                    text = "${d.members.size} üye",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            // Action row
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                if (isAdmin) {
                    ActionTile(
                        icon = Icons.Default.GroupAdd,
                        label = "Üye ekle",
                        onClick = { addOpen = true },
                        modifier = Modifier.weight(1f),
                    )
                }
                ActionTile(
                    icon = Icons.AutoMirrored.Filled.Logout,
                    label = "Gruptan ayrıl",
                    onClick = { leaveConfirm = true },
                    danger = true,
                    modifier = Modifier.weight(1f),
                )
                if (myRole == "Owner") {
                    ActionTile(
                        icon = Icons.Default.Delete,
                        label = "Grubu sil",
                        onClick = { deleteConfirm = true },
                        danger = true,
                        modifier = Modifier.weight(1f),
                    )
                }
            }
            if (onOpenSecurity != null) {
                val encrypted = E2ee.isGroupEncrypted(conversationId)
                Surface(
                    modifier = Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 12.dp),
                    shape = MaterialTheme.shapes.medium,
                    onClick = { onOpenSecurity(d.name ?: "Grup") },
                ) {
                    Column(modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp)) {
                        Text("Şifreleme", style = MaterialTheme.typography.titleSmall)
                        Text(
                            if (encrypted) "Uçtan uca şifreli" else "Uçtan uca şifreli değil",
                            style = MaterialTheme.typography.bodySmall,
                            color = if (encrypted) MaterialTheme.colorScheme.tertiary
                            else MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
            Spacer(Modifier.size(16.dp))

            // Members
            Text(
                text = "Üyeler",
                style = MaterialTheme.typography.titleSmall,
                modifier = Modifier.padding(horizontal = 16.dp),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                items(d.members, key = { it.userId }) { m ->
                    MemberRow(
                        m = m,
                        isMe = m.userId == currentUserId,
                        canRemove = isAdmin && m.userId != currentUserId && m.role != "Owner",
                        onRemove = { removeConfirm = m },
                    )
                }
            }
        }
    }

    // Rename dialog
    if (renameOpen) {
        AlertDialog(
            onDismissRequest = { renameOpen = false },
            title = { Text("Grubu yeniden adlandır") },
            text = {
                OutlinedTextField(
                    value = renameText,
                    onValueChange = { if (it.length <= 100) renameText = it },
                    singleLine = true,
                    colors = mimirFieldColors(),
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    val n = renameText.trim()
                    if (n.isEmpty()) { renameOpen = false; return@TextButton }
                    scope.launch {
                        when (val r = msgApi.renameGroup(conversationId, n)) {
                            is ApiResult.Success -> { renameOpen = false; reload() }
                            is ApiResult.Error -> errorText = "Düzenlenemedi (HTTP ${r.code})"
                            is ApiResult.Failure -> errorText = "Bağlantı: ${r.cause.message}"
                        }
                    }
                }) { Text("Kaydet") }
            },
            dismissButton = {
                TextButton(onClick = { renameOpen = false }) { Text("İptal") }
            },
        )
    }

    // Add member sheet
    if (addOpen) {
        val existingIds = detail?.members?.map { it.userId }?.toSet() ?: emptySet()
        AddMemberDialog(
            accessToken = accessToken,
            existingIds = existingIds,
            onAdd = { friend ->
                // Hata iletinin arkasında kalmasın diye pencere önce kapanır.
                addOpen = false
                decide(done = { reload() }, onApproval = { review(friend) }) {
                    MessageBox.withGroups { it.addMembers(conversationId, listOf(friend.userId)) }
                }
            },
            onDismiss = { addOpen = false },
        )
    }

    // Leave confirm
    if (leaveConfirm) {
        val alone = detail?.members?.size == 1
        AlertDialog(
            onDismissRequest = { leaveConfirm = false },
            title = { Text("Gruptan ayrıl") },
            text = {
                Text(
                    when {
                        alone -> "Grupta senden başka kimse yok. Ayrılırsan grup ve mesajları silinir."
                        myRole == "Owner" -> "Grubun sahibi sensin. Ayrılırsan sahiplik bir yöneticiye, yoksa en eski üyeye geçer."
                        else -> "Grubun mesajları bu telefondan silinir. Geri dönmen için bir yöneticinin seni eklemesi gerekir."
                    }
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    leaveConfirm = false
                    decide(done = { onLeft() }) { MessageBox.leave(accessToken, currentUserId, conversationId) }
                }) { Text("Ayrıl") }
            },
            dismissButton = { TextButton(onClick = { leaveConfirm = false }) { Text("Vazgeç") } },
        )
    }

    // Delete group confirm
    if (deleteConfirm) {
        AlertDialog(
            onDismissRequest = { deleteConfirm = false },
            title = { Text("Grubu sil") },
            text = { Text("\"${detail?.name ?: "Grup"}\" mesajları ve odasıyla birlikte herkes için silinir. Geri alınamaz.") },
            confirmButton = {
                TextButton(onClick = {
                    deleteConfirm = false
                    scope.launch {
                        when (val r = msgApi.deleteGroup(conversationId)) {
                            is ApiResult.Success -> onLeft()
                            is ApiResult.Error -> errorText = "Silinemedi (HTTP ${r.code}) ${r.errorKey ?: ""}"
                            is ApiResult.Failure -> errorText = "Bağlantı: ${r.cause.message}"
                        }
                    }
                }) { Text("Herkes için sil", color = MaterialTheme.colorScheme.error) }
            },
            dismissButton = { TextButton(onClick = { deleteConfirm = false }) { Text("Vazgeç") } },
        )
    }

    // Remove member confirm
    val targetRemove = removeConfirm
    if (targetRemove != null) {
        AlertDialog(
            onDismissRequest = { removeConfirm = null },
            title = { Text("Üyeyi çıkar") },
            text = { Text("@${targetRemove.username} bu gruptan çıkarılsın mı?") },
            confirmButton = {
                TextButton(onClick = {
                    removeConfirm = null
                    decide(done = { reload() }, onApproval = { onOpenSecurity?.invoke(detail?.name ?: "Grup") }) {
                        MessageBox.withGroups { it.removeMember(conversationId, targetRemove.userId) }
                    }
                }) { Text("Çıkar") }
            },
            dismissButton = {
                TextButton(onClick = { removeConfirm = null }) { Text("Vazgeç") }
            },
        )
    }
}

@Composable
private fun ActionTile(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    danger: Boolean = false,
) {
    Surface(
        modifier = modifier,
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surface,
        onClick = onClick,
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(vertical = 14.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Icon(
                icon,
                contentDescription = null,
                tint = if (danger) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary,
            )
            Spacer(Modifier.size(6.dp))
            Text(
                label,
                style = MaterialTheme.typography.labelMedium,
                color = if (danger) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
            )
        }
    }
}

@Composable
private fun MemberRow(
    m: ConversationMemberDto,
    isMe: Boolean,
    canRemove: Boolean,
    onRemove: () -> Unit,
) {
    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.medium,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            MimirAvatar(username = m.username, size = 40.dp)
            Spacer(Modifier.size(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = "@${m.username}${if (isMe) " (sen)" else ""}",
                    style = MaterialTheme.typography.titleSmall,
                )
                if (m.role != "Member") {
                    Text(
                        text = if (m.role == "Owner") "Sahibi" else "Yönetici",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.secondary,
                    )
                }
            }
            if (canRemove) {
                IconButton(onClick = onRemove) {
                    Icon(
                        Icons.Default.PersonRemove,
                        contentDescription = "Çıkar",
                        tint = MaterialTheme.colorScheme.error,
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AddMemberDialog(
    accessToken: String,
    existingIds: Set<String>,
    onAdd: (FriendDto) -> Unit,
    onDismiss: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val friendsApi = remember(accessToken) { Apis.friends(accessToken) }
    var friends by remember { mutableStateOf<List<FriendDto>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }

    LaunchedEffect(Unit) {
        when (val r = friendsApi.listFriends()) {
            is ApiResult.Success -> friends = r.value.filter { it.userId !in existingIds }
            else -> {}
        }
        loading = false
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Üye ekle") },
        text = {
            if (loading) {
                Box(modifier = Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator()
                }
            } else if (friends.isEmpty()) {
                Text("Eklenebilecek arkadaş kalmadı.")
            } else {
                LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    items(friends, key = { it.userId }) { f ->
                        Surface(
                            modifier = Modifier.fillMaxWidth(),
                            shape = MaterialTheme.shapes.medium,
                            onClick = { onAdd(f) },
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                MimirAvatar(username = f.username, size = 36.dp)
                                Spacer(Modifier.size(12.dp))
                                Text("@${f.username}")
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Kapat") }
        },
    )
}
