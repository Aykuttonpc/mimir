package com.aykutcincik.mimir.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.crypto.E2ee
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.ui.components.MimirCard
import com.aykutcincik.mimir.ui.components.MimirPrimaryButton
import com.aykutcincik.mimir.ui.components.MimirTopBar
import kotlinx.coroutines.launch

/** Bir kişinin güvenlik kodu ve cihazları; [username] boşsa kendi cihazlarımız. */
@Composable
fun SecurityScreen(userId: String, username: String?, onBack: () -> Unit) {
    val mine = username == null
    val scope = rememberCoroutineScope()
    var info by remember { mutableStateOf<E2ee.Security?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf<E2ee.Device?>(null) }

    fun run(block: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        scope.launch {
            try {
                block()
                info = E2ee.security(userId)
            } catch (e: E2eeException) {
                error = e.message
            }
            busy = false
        }
    }

    LaunchedEffect(userId) { run {} }

    Scaffold(topBar = { MimirTopBar(title = if (mine) "Cihazlarım" else "@$username", onBack = onBack) }) { padding ->
        Column(
            modifier = Modifier.fillMaxSize().padding(padding).verticalScroll(rememberScrollState()).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            val current = info
            if (current == null) {
                if (busy) CircularProgressIndicator()
                else TextButton(onClick = { run {} }) { Text("Tekrar dene") }
                return@Column
            }

            if (!mine) {
                MimirCard {
                    Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("Güvenlik kodu", style = MaterialTheme.typography.titleMedium)
                        Text(
                            current.safetyNumber ?: "Bu kişinin şifreleme destekli cihazı yok.",
                            fontFamily = FontFamily.Monospace,
                            style = MaterialTheme.typography.bodyLarge,
                        )
                        Text(
                            "Yan yanayken ya da sesini tanıdığın bir aramada karşılaştırın. İki telefonda aynıysa " +
                                "araya giren yoktur.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }

            current.devices.forEach { device ->
                DeviceCard(
                    device = device,
                    mine = mine,
                    busy = busy,
                    onApprove = { run { E2ee.approveOwnDevice(device) } },
                    onRemove = { removing = device },
                )
            }

            val waiting = current.devices.filter { !it.trusted }.map { it.curve25519 }
            if (!mine && waiting.isNotEmpty()) {
                Text(
                    "Bu kişinin onaylanmamış cihazı var. Uygulamayı yeniden kurmuş ya da yeni bir cihaz eklemiş " +
                        "olabilir; başka biri de olabilir. Emin değilsen önce kendisine sor.",
                    style = MaterialTheme.typography.bodySmall,
                )
                MimirPrimaryButton(
                    text = "Bu cihazlara güven",
                    enabled = !busy,
                    onClick = { run { E2ee.trustDevices(userId, waiting) } },
                )
            }
        }
    }

    removing?.let { device ->
        AlertDialog(
            onDismissRequest = { removing = null },
            title = { Text("Cihaz kaldırılsın mı?") },
            text = {
                Text(
                    "${device.label} artık yeni mesajları açamaz. Cihaz sende değilse şifreni de değiştir; " +
                        "yoksa yeniden eklenebilir.",
                )
            },
            confirmButton = {
                TextButton(onClick = { removing = null; run { E2ee.removeOwnDevice(device) } }) { Text("Kaldır") }
            },
            dismissButton = { TextButton(onClick = { removing = null }) { Text("Vazgeç") } },
        )
    }
}

@Composable
private fun DeviceCard(
    device: E2ee.Device,
    mine: Boolean,
    busy: Boolean,
    onApprove: () -> Unit,
    onRemove: () -> Unit,
) {
    MimirCard {
        Row(
            modifier = Modifier.fillMaxWidth().padding(16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(device.label.ifBlank { "Adsız cihaz" }, style = MaterialTheme.typography.titleSmall)
                Text(
                    when {
                        device.thisDevice -> "Bu cihaz"
                        device.trusted -> "Onaylı"
                        mine -> "Onay bekliyor. Sen mi ekledin?"
                        else -> "Onay bekliyor"
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = if (device.trusted) MaterialTheme.colorScheme.onSurfaceVariant
                    else MaterialTheme.colorScheme.error,
                )
            }
            if (mine && !device.thisDevice) {
                if (!device.trusted) TextButton(onClick = onApprove, enabled = !busy) { Text("Onayla") }
                TextButton(onClick = onRemove, enabled = !busy) { Text("Kaldır") }
            }
        }
    }
}

/** Kayıtlı kimlik açılamadığında sessizce yenisi üretilmez; ne kaybedileceği söylenip sorulur. */
@Composable
fun BrokenStoreDialog(onReset: () -> Unit, onLogout: () -> Unit) {
    AlertDialog(
        onDismissRequest = {},
        title = { Text("Şifreleme anahtarı açılamıyor") },
        text = {
            Text(
                "Bu telefondaki şifreleme kaydı bozulmuş. Sıfırlarsan bu telefondaki eski mesajlar silinir ve " +
                    "yazıştığın kişiler güvenlik kodunun değiştiğini görür.",
            )
        },
        confirmButton = { TextButton(onClick = onReset) { Text("Sıfırla") } },
        dismissButton = { TextButton(onClick = onLogout) { Text("Çıkış yap") } },
    )
}
