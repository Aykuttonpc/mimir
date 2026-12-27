package com.aykutcincik.mimir.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.ui.components.MimirTextField
import com.aykutcincik.mimir.ui.components.MimirTopBar
import kotlinx.coroutines.launch

@Composable
fun DeleteAccountScreen(accessToken: String, onBack: () -> Unit, onDeleted: () -> Unit) {
    val scope = rememberCoroutineScope()
    val api = remember { Apis.mimir() }
    var password by remember { mutableStateOf("") }
    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    Scaffold(topBar = { MimirTopBar(title = "Hesabı sil", onBack = onBack) }) { padding ->
        Column(
            modifier = Modifier.fillMaxSize().padding(padding).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Spacer(Modifier.height(8.dp))
            Text("Bu işlem geri alınamaz.", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.error)
            Text(
                "Profilin, arkadaşların, ders ve odak kayıtların, teslim edilmemiş mesajların ve bu telefondaki bütün sohbetler silinir. " +
                    "Gruplardan çıkarsın; sahibi olduğun grup başka bir üyeye geçer.",
                style = MaterialTheme.typography.bodyMedium,
            )
            Text(
                "Karşındakilerin cihazına ulaşmış mesajlar onlarda kalır; adın yerine \"Silinmiş hesap\" yazar. " +
                    "Sunucunun yedeklerindeki eski kayıtlar, yedekler yenilendikçe silinir.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            MimirTextField(
                value = password,
                onValueChange = { password = it; error = null },
                label = "Şifren",
                isPassword = true,
                enabled = !loading,
            )
            error?.let { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
            Button(
                modifier = Modifier.fillMaxWidth(),
                enabled = !loading && password.isNotEmpty(),
                colors = ButtonDefaults.buttonColors(
                    containerColor = MaterialTheme.colorScheme.error,
                    contentColor = MaterialTheme.colorScheme.onError,
                ),
                onClick = {
                    loading = true
                    error = null
                    scope.launch {
                        when (val r = api.deleteAccount(accessToken, password)) {
                            is ApiResult.Success -> onDeleted()
                            is ApiResult.Error -> error = when (r.errorKey) {
                                "current_password_incorrect" -> "Şifre yanlış."
                                "last_admin" -> "Bu sunucunun tek yöneticisisin. Hesabını silmeden önce başka bir yönetici gerekir."
                                else -> "Hesap silinemedi (HTTP ${r.code})."
                            }
                            is ApiResult.Failure -> error = "Yanıt alınamadı. Bağlantını denetleyip yeniden dene."
                        }
                        loading = false
                    }
                },
            ) { Text(if (loading) "Siliniyor..." else "Hesabımı kalıcı olarak sil") }
            Spacer(Modifier.height(24.dp))
        }
    }
}
