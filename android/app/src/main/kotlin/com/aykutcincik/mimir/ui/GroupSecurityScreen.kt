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
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.crypto.MessageBox
import com.aykutcincik.mimir.crypto.ffi.GroupEngine
import com.aykutcincik.mimir.crypto.ffi.GroupMember
import com.aykutcincik.mimir.crypto.ffi.GroupSecurityView
import com.aykutcincik.mimir.ui.components.MimirCard
import com.aykutcincik.mimir.ui.components.MimirPrimaryButton
import com.aykutcincik.mimir.ui.components.MimirSecondaryButton
import com.aykutcincik.mimir.ui.components.MimirTopBar
import kotlinx.coroutines.launch

private const val SERVER_SEES =
    "Grubun adı, üyeleri, mesajların ne zaman ve kimden geldiği, aramada kimlerin olduğu ve Pomodoro odası " +
        "sunucuya görünür."

/** Grup sohbetinin başlığında ve uyarı şeridinde yazan. [locked] yalnızca her şey yolundaysa doğrudur. */
internal class GroupTrust(val text: String, val locked: Boolean, val banner: String? = null, val offersEncryption: Boolean = false)

internal fun groupTrust(encrypted: Boolean, view: GroupSecurityView?, myId: String): GroupTrust {
    if (!encrypted) {
        val ready = view?.canEncrypt == true
        return GroupTrust(
            "uçtan uca şifreli değil", locked = false,
            banner = if (ready) "Bu grup uçtan uca şifreli değil. Bütün üyeler hazır." else null,
            offersEncryption = ready,
        )
    }
    if (view != null && !view.joined) return GroupTrust("anahtar bekleniyor", locked = false, banner = view.text)
    val waiting = view?.members?.filter { it.needsApproval }.orEmpty()
    if (waiting.isEmpty()) {
        val late = view?.members?.filter { it.waiting }.orEmpty().joinToString { it.username }
        return GroupTrust(
            "uçtan uca şifreli", locked = true,
            banner = if (late.isEmpty()) null else "Uygulamasını güncelleyince katılacak: $late.",
        )
    }
    val names = waiting.joinToString { if (it.userId == myId) "kendi cihazın" else it.username }
    return GroupTrust(
        "onay bekleyen cihaz var", locked = false,
        banner = "Onayını bekleyen cihaz var: $names. Onaylayana kadar bu gruba yazamayabilirsin, " +
            "o cihazdan gelenler de bekler.",
    )
}

/** Durum kesin değilse her haberde yeniden sorulur. */
internal fun groupUnsettled(encrypted: Boolean, view: GroupSecurityView?): Boolean =
    view == null || view.encrypted != encrypted || (view.encrypted && !view.joined) ||
        view.members.any { it.needsApproval || it.left || it.waiting }

private fun memberNote(view: GroupSecurityView, m: GroupMember): String {
    if (m.left) return "Gruptan ayrıldı. Sıradaki mesajdan önce anahtar yenilenir."
    if (m.needsApproval) return "Cihazı onayını bekliyor"
    if (m.waiting) return "Uygulamasını güncelleyince katılacak"
    if (!view.encrypted) {
        val blocker = view.blockers.firstOrNull { it.username == m.username } ?: return "Hazır"
        return blocker.label?.let { "$it: uygulama güncellenmeli" } ?: "Henüz hiçbir cihazda oturumu yok"
    }
    return if (m.devices > 0u) "Mesajları ${m.devices} cihazda okuyabilir" else "Mesajları henüz okuyamıyor"
}

private enum class Decision { Encrypt, Reset }

/** Grubun şifreleme durumu ve kararları (ADR-028). Kararı çekirdek verir; burası gösterir ve onay ister. */
@Composable
fun GroupSecurityScreen(
    currentUserId: String,
    conversationId: String,
    title: String,
    onBack: () -> Unit,
    onReview: (userId: String, username: String?) -> Unit,
    startsEncrypting: Boolean = false,
) {
    val scope = rememberCoroutineScope()
    var view by remember { mutableStateOf<GroupSecurityView?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var asking by remember { mutableStateOf<Decision?>(null) }

    fun run(then: () -> Unit = {}, work: (GroupEngine) -> Unit) {
        if (busy) return
        busy = true
        error = null
        scope.launch {
            try {
                MessageBox.withGroups(work)
            } catch (e: E2eeException) {
                error = e.message
            }
            // Yarıda kalan karar da durumu değiştirmiş olabilir.
            try {
                view = MessageBox.withGroups { it.security(conversationId) }
            } catch (e: E2eeException) {
                error = error ?: e.message
            }
            busy = false
            then()
        }
    }

    LaunchedEffect(conversationId) {
        // Sohbetteki çağrıdan gelindiyse onay penceresi hemen açılır.
        run(then = {
            val ready = view?.let { it.canEncrypt && it.members.none { m -> m.needsApproval } } == true
            if (startsEncrypting && ready) asking = Decision.Encrypt
        }) {}
    }

    fun names(members: List<GroupMember>) =
        members.joinToString { if (it.userId == currentUserId) "sen" else it.username }

    Scaffold(topBar = { MimirTopBar(title = "$title: güvenlik", onBack = onBack) }) { padding ->
        Column(
            modifier = Modifier.fillMaxSize().padding(padding).verticalScroll(rememberScrollState()).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            val current = view
            if (current == null) {
                if (busy) CircularProgressIndicator()
                else TextButton(onClick = { run {} }) { Text("Tekrar dene") }
                return@Column
            }

            Text(
                current.text,
                color = if (current.encrypted && current.joined) MaterialTheme.colorScheme.tertiary
                else MaterialTheme.colorScheme.onSurface,
            )
            Text(
                if (current.encrypted) "Mesajları okuyabilenler" else "Üyeler",
                style = MaterialTheme.typography.titleMedium,
            )
            current.members.forEach { m ->
                val me = m.userId == currentUserId
                MimirCard {
                    Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                if (me) "@${m.username} (sen)" else "@${m.username}",
                                style = MaterialTheme.typography.titleSmall,
                            )
                            Text(
                                memberNote(current, m),
                                style = MaterialTheme.typography.bodySmall,
                                color = if (m.needsApproval) MaterialTheme.colorScheme.error
                                else MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        if (m.needsApproval) {
                            TextButton(onClick = { onReview(m.userId, m.username.takeUnless { me }) }) {
                                Text("İncele")
                            }
                        }
                    }
                }
            }
            Text(
                SERVER_SEES,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (busy) CircularProgressIndicator()
            if (current.canEncrypt) {
                MimirPrimaryButton(
                    text = "Şifrelemeyi aç",
                    enabled = !busy && current.members.none { it.needsApproval },
                    onClick = { asking = Decision.Encrypt },
                )
            }
            if (current.canReset) {
                MimirSecondaryButton(
                    text = "Şifrelemeyi baştan kur",
                    enabled = !busy,
                    onClick = { asking = Decision.Reset },
                )
            }
        }
    }

    val decision = asking
    val shown = view
    if (decision != null && shown != null) {
        val encrypt = decision == Decision.Encrypt
        AlertDialog(
            onDismissRequest = { asking = null },
            title = { Text(if (encrypt) "Şifrelemeyi aç" else "Şifrelemeyi baştan kur") },
            text = {
                Text(
                    if (encrypt) {
                        "Grup şu kişilerle şifrelenecek: ${names(shown.members)}.\n\nBundan sonraki mesajları " +
                            "yalnızca onların cihazları okuyabilir. Önceki mesajlar şifresiz gönderilmişti, öyle " +
                            "kalır.\n\nBu geri alınamaz. Eski sürüm kullanan bir cihaz, güncellenene kadar bu " +
                            "grupta yazamaz ve okuyamaz."
                    } else {
                        "Grup yeni bir anahtarla yeniden kurulur. İçinde olacaklar: " +
                            "${names(shown.members.filterNot { it.left })}.\n\nYalnızca grupta mesajlar " +
                            "açılmıyorsa gerekir. Henüz okunmamış mesajlar bir daha açılamayabilir."
                    },
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    asking = null
                    run { if (encrypt) it.encrypt(conversationId) else it.reset(conversationId) }
                }) {
                    if (encrypt) Text("Şifrelemeyi aç")
                    else Text("Baştan kur", color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { asking = null }) { Text("Vazgeç") } },
        )
    }
}
