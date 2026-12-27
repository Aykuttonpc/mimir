package com.aykutcincik.mimir.ui

import android.content.Intent
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Logout
import androidx.compose.material.icons.filled.AdminPanelSettings
import androidx.compose.material.icons.filled.AutoAwesome
import androidx.compose.material.icons.filled.DarkMode
import androidx.compose.material.icons.filled.DeleteForever
import androidx.compose.material.icons.filled.Devices
import androidx.compose.material.icons.filled.LightMode
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.Avatars
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.MeDto
import com.aykutcincik.mimir.data.UpdatePrivacyRequest
import androidx.compose.material3.Switch
import com.aykutcincik.mimir.ui.components.MimirAvatar
import com.aykutcincik.mimir.ui.components.MimirCard
import com.aykutcincik.mimir.ui.components.MimirSecondaryButton
import com.aykutcincik.mimir.ui.components.MimirTopBar
import com.aykutcincik.mimir.ui.theme.ThemeMode
import com.aykutcincik.mimir.ui.theme.ThemePreference
import kotlinx.coroutines.launch

@Composable
fun ProfileTab(
    accessToken: String,
    isAdmin: Boolean,
    onChangePassword: () -> Unit,
    onDeleteAccount: () -> Unit,
    onOpenDevices: () -> Unit,
    onOpenStory: () -> Unit,
    onOpenAdmin: (() -> Unit)?,
    onLogout: () -> Unit,
) {
    val ctx = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val scope = rememberCoroutineScope()
    val api = remember(accessToken) { Apis.friends(accessToken) }
    val themePref = remember { ThemePreference(ctx) }
    val themeMode by themePref.mode.collectAsState(initial = ThemeMode.System)

    var me by remember { mutableStateOf<MeDto?>(null) }
    var loading by remember { mutableStateOf(true) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var regenerating by remember { mutableStateOf(false) }

    suspend fun reload() {
        loading = true
        errorText = null
        when (val r = api.me()) {
            is ApiResult.Success -> me = r.value
            is ApiResult.Error -> errorText = "Profil alınamadı (HTTP ${r.code})"
            is ApiResult.Failure -> errorText = "Bağlantı hatası: ${r.cause.message}"
        }
        loading = false
    }

    LaunchedEffect(Unit) { reload() }

    Scaffold(topBar = { MimirTopBar(title = "Profilim") }) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            if (loading) {
                Box(modifier = Modifier.fillMaxWidth().padding(40.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator()
                }
                return@Column
            }
            if (errorText != null) {
                Text(errorText!!, color = MaterialTheme.colorScheme.error)
                return@Column
            }
            val u = me ?: return@Column

            Spacer(Modifier.height(4.dp))

            MimirCard {
                Column {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        MimirAvatar(username = u.username, size = 72.dp, ring = true, online = true)
                        Spacer(Modifier.size(16.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "@${u.username}",
                                style = MaterialTheme.typography.headlineSmall,
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                            Text(
                                text = u.email,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            if (u.isAdmin) {
                                Spacer(Modifier.height(6.dp))
                                Surface(shape = MaterialTheme.shapes.small, color = MaterialTheme.colorScheme.secondary) {
                                    Text(
                                        text = "ADMIN",
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.onSecondary,
                                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
                                    )
                                }
                            }
                        }
                    }
                    Spacer(Modifier.height(12.dp))
                    AvatarButtons(u.username)
                }
            }

            MimirCard {
                Column {
                    Text("Mimir’in Hikâyesi", style = MaterialTheme.typography.titleMedium)
                    Spacer(Modifier.height(4.dp))
                    Text(
                        text = "On bölümlük üç boyutlu bir anlatı",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.height(12.dp))
                    MimirSecondaryButton(text = "Hikâyeyi aç", modifier = Modifier.fillMaxWidth(), onClick = onOpenStory)
                }
            }

            // Gizlilik: son görülme ve okundu bilgisi
            MimirCard {
                Column {
                    Text("Gizlilik", style = MaterialTheme.typography.titleMedium)
                    Spacer(Modifier.height(8.dp))
                    PrivacySwitch(
                        title = "Son görülme ve çevrimiçi",
                        description = "Kapalıyken arkadaşların ne zaman çevrimiçi olduğunu görmez; sunucu da saklamaz.",
                        checked = u.shareLastSeen,
                        onChange = { on ->
                            me = u.copy(shareLastSeen = on)
                            scope.launch {
                                if (api.updatePrivacy(UpdatePrivacyRequest(shareLastSeen = on)) !is ApiResult.Success) {
                                    me = u
                                    Toast.makeText(ctx, "Ayar kaydedilemedi", Toast.LENGTH_SHORT).show()
                                }
                            }
                        },
                    )
                    Spacer(Modifier.height(8.dp))
                    PrivacySwitch(
                        title = "Okundu bilgisi",
                        description = "Kapalıyken mesajları okuduğun karşı tarafa bildirilmez.",
                        checked = u.shareReadReceipts,
                        onChange = { on ->
                            me = u.copy(shareReadReceipts = on)
                            scope.launch {
                                if (api.updatePrivacy(UpdatePrivacyRequest(shareReadReceipts = on)) !is ApiResult.Success) {
                                    me = u
                                    Toast.makeText(ctx, "Ayar kaydedilemedi", Toast.LENGTH_SHORT).show()
                                }
                            }
                        },
                    )
                }
            }

            // Friend key
            MimirCard {
                Column {
                    Text("Arkadaşlık Anahtarın", style = MaterialTheme.typography.titleMedium)
                    Spacer(Modifier.height(4.dp))
                    Text(
                        text = "Bu anahtarı sadece tanıdıklarınla paylaş.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.height(12.dp))
                    Surface(
                        modifier = Modifier.fillMaxWidth(),
                        shape = MaterialTheme.shapes.medium,
                        color = MaterialTheme.colorScheme.surfaceVariant,
                    ) {
                        Text(
                            text = u.friendKey ?: "(henüz üretilmedi)",
                            style = MaterialTheme.typography.titleMedium.copy(fontFamily = FontFamily.Monospace),
                            color = MaterialTheme.colorScheme.onSurface,
                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 14.dp),
                        )
                    }
                    Spacer(Modifier.height(12.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        MimirSecondaryButton(
                            text = "Kopyala",
                            modifier = Modifier.weight(1f),
                            onClick = {
                                u.friendKey?.let {
                                    clipboard.setText(AnnotatedString(it))
                                    Toast.makeText(ctx, "Anahtar kopyalandı", Toast.LENGTH_SHORT).show()
                                }
                            },
                        )
                        MimirSecondaryButton(
                            text = "Paylaş",
                            modifier = Modifier.weight(1f),
                            onClick = {
                                u.friendKey?.let { key ->
                                    val msg = "Mimir arkadaşlık anahtarım: $key\n\nMimir'i aç → Arkadaş Ekle → bu anahtarı yapıştır."
                                    val intent = Intent(Intent.ACTION_SEND).apply {
                                        type = "text/plain"
                                        putExtra(Intent.EXTRA_TEXT, msg)
                                    }
                                    ctx.startActivity(Intent.createChooser(intent, "Anahtarı paylaş"))
                                }
                            },
                        )
                    }
                    Spacer(Modifier.height(8.dp))
                    MimirSecondaryButton(
                        text = if (regenerating) "Üretiliyor..." else "Yeni Anahtar Üret",
                        modifier = Modifier.fillMaxWidth(),
                        enabled = !regenerating,
                        onClick = {
                            regenerating = true
                            scope.launch {
                                val r = api.regenerateFriendKey()
                                if (r is ApiResult.Success) {
                                    me = u.copy(friendKey = r.value.friendKey)
                                    Toast.makeText(ctx, "Yeni anahtar üretildi", Toast.LENGTH_SHORT).show()
                                } else {
                                    Toast.makeText(ctx, "Hata", Toast.LENGTH_SHORT).show()
                                }
                                regenerating = false
                            }
                        },
                    )
                }
            }

            // Theme selector
            MimirCard {
                Column {
                    Text("Görünüm", style = MaterialTheme.typography.titleMedium)
                    Spacer(Modifier.height(4.dp))
                    Text(
                        text = "Tema modunu seç",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.height(12.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        ThemeChip("Sistem", Icons.Filled.AutoAwesome, themeMode == ThemeMode.System) {
                            scope.launch { themePref.set(ThemeMode.System) }
                        }
                        ThemeChip("Açık", Icons.Filled.LightMode, themeMode == ThemeMode.Light) {
                            scope.launch { themePref.set(ThemeMode.Light) }
                        }
                        ThemeChip("Koyu", Icons.Filled.DarkMode, themeMode == ThemeMode.Dark) {
                            scope.launch { themePref.set(ThemeMode.Dark) }
                        }
                    }
                }
            }

            // Actions
            MimirCard {
                Column {
                    Text("Hesap", style = MaterialTheme.typography.titleMedium)
                    Spacer(Modifier.height(12.dp))
                    if (onOpenAdmin != null) {
                        ActionRow(Icons.Filled.AdminPanelSettings, "Admin Paneli", onOpenAdmin)
                    }
                    ActionRow(Icons.Filled.Devices, "Cihazlarım", onOpenDevices)
                    ActionRow(Icons.Filled.Lock, "Şifre değiştir", onChangePassword)
                    ActionRow(
                        Icons.AutoMirrored.Filled.Logout,
                        "Çıkış",
                        onLogout,
                        tint = MaterialTheme.colorScheme.error,
                    )
                    ActionRow(
                        Icons.Filled.DeleteForever,
                        "Hesabı sil",
                        onDeleteAccount,
                        tint = MaterialTheme.colorScheme.error,
                    )
                }
            }

            Spacer(Modifier.height(48.dp))
        }
    }
}

@Composable
private fun androidx.compose.foundation.layout.RowScope.ThemeChip(
    label: String,
    icon: ImageVector,
    selected: Boolean,
    onClick: () -> Unit,
) {
    FilterChip(
        selected = selected,
        onClick = onClick,
        label = { Text(label) },
        leadingIcon = { Icon(icon, contentDescription = null, modifier = Modifier.size(18.dp)) },
        modifier = Modifier.weight(1f),
        shape = MaterialTheme.shapes.medium,
    )
}

@Composable
private fun ActionRow(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    tint: Color = MaterialTheme.colorScheme.onSurface,
) {
    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.medium,
        color = Color.Transparent,
        onClick = onClick,
    ) {
        Row(
            modifier = Modifier.padding(vertical = 12.dp, horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(icon, contentDescription = null, tint = tint)
            Spacer(Modifier.size(14.dp))
            Text(label, style = MaterialTheme.typography.bodyLarge, color = tint)
        }
    }
}

@Composable
private fun AvatarButtons(username: String) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    fun save(work: suspend () -> String?) {
        busy = true
        scope.launch {
            work()?.let { Toast.makeText(ctx, it, Toast.LENGTH_LONG).show() }
            busy = false
        }
    }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) save { Avatars.set(ctx, uri) }
    }
    val has = username in Avatars.photos
    Column {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            MimirSecondaryButton(
                text = if (has) "Fotoğrafı değiştir" else "Fotoğraf seç",
                modifier = Modifier.weight(1f),
                enabled = !busy,
                onClick = { picker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
            )
            if (has) {
                MimirSecondaryButton(text = "Kaldır", enabled = !busy, onClick = { save { Avatars.remove() } })
            }
        }
        Spacer(Modifier.height(8.dp))
        Text(
            text = "Fotoğrafını yalnızca arkadaşların görür. Mesajların gibi cihazında şifrelenir, sunucu açamaz.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun PrivacySwitch(title: String, description: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Column(modifier = Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            Text(
                text = description,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Spacer(Modifier.size(12.dp))
        Switch(checked = checked, onCheckedChange = onChange)
    }
}
