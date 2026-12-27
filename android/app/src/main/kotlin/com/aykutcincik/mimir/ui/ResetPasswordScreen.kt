package com.aykutcincik.mimir.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.ResetPasswordRequest
import com.aykutcincik.mimir.ui.components.MimirPrimaryButton
import com.aykutcincik.mimir.ui.components.MimirTextField
import com.aykutcincik.mimir.ui.components.MimirTextLink
import com.aykutcincik.mimir.ui.components.MimirTopBar
import kotlinx.coroutines.launch

/** Kod isteme ve yeni şifre; doğrulama e-postası ulaşmayan kayıtlar da buradan ilerler. */
@Composable
fun ResetPasswordScreen(onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val api = remember { Apis.mimir() }

    // Koda bakmak için e-posta uygulamasına geçilince adım kaybolmasın.
    var account by rememberSaveable { mutableStateOf("") }
    var sent by rememberSaveable { mutableStateOf(false) }
    var code by rememberSaveable { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var again by remember { mutableStateOf("") }
    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var result by rememberSaveable { mutableStateOf<String?>(null) }

    fun explain(r: ApiResult<*>): String = when (r) {
        is ApiResult.Error -> when {
            r.code == 429 -> "Çok sık denedin. Bir dakika sonra yeniden dene."
            r.code == 400 -> "Kod geçersiz ya da süresi dolmuş."
            else -> "Sunucu hatası (${r.code})."
        }
        else -> "Sunucuya ulaşılamadı."
    }

    fun request() {
        loading = true
        error = null
        scope.launch {
            when (val r = api.forgotPassword(account.trim())) {
                is ApiResult.Success -> { code = ""; sent = true }
                else -> error = explain(r)
            }
            loading = false
        }
    }

    fun reset() {
        error = when {
            code.isBlank() -> "E-postadaki kodu yaz."
            password.length !in 8..72 -> "Şifre 8-72 karakter olmalı."
            password != again -> "Şifreler eşleşmiyor."
            else -> null
        }
        if (error != null) return
        loading = true
        scope.launch {
            when (val r = api.resetPassword(ResetPasswordRequest(account.trim(), code.trim(), password))) {
                is ApiResult.Success -> result = if (r.value.status == "Active") {
                    "Şifren yenilendi. Yeni şifrenle giriş yapabilirsin."
                } else {
                    "Şifren yenilendi, e-postan doğrulandı. Yönetici onaylayınca giriş yapabilirsin."
                }
                else -> error = explain(r)
            }
            loading = false
        }
    }

    BackHandler(onBack = onBack)
    Scaffold(topBar = { MimirTopBar(title = "Şifre yenile", onBack = onBack) }) { padding ->
        Column(
            modifier = Modifier.fillMaxSize().padding(padding).imePadding()
                .verticalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Spacer(Modifier.height(8.dp))
            Text(
                text = result ?: if (sent) {
                    "Bu hesap varsa e-postasına 8 haneli bir kod gitti. Gelmediyse istenmeyen posta klasörüne de bak."
                } else {
                    "Hesabını yaz, e-postana 15 dakika geçerli bir kod gönderelim. Doğrulama e-postası ulaşmadıysa da bu yolu kullan."
                },
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (result != null) {
                MimirPrimaryButton(text = "Girişe dön", modifier = Modifier.fillMaxWidth(), onClick = onBack)
                return@Column
            }
            MimirTextField(
                value = account,
                onValueChange = { account = it; error = null },
                label = "Kullanıcı adı ya da e-posta",
                keyboardType = KeyboardType.Email,
                enabled = !loading && !sent,
            )
            if (sent) {
                MimirTextField(
                    value = code,
                    onValueChange = { code = it; error = null },
                    label = "E-postadaki kod",
                    keyboardType = KeyboardType.Number,
                    enabled = !loading,
                )
                MimirTextField(
                    value = password,
                    onValueChange = { password = it; error = null },
                    label = "Yeni şifre (en az 8 karakter)",
                    isPassword = true,
                    enabled = !loading,
                )
                MimirTextField(
                    value = again,
                    onValueChange = { again = it; error = null },
                    label = "Yeni şifre (tekrar)",
                    isPassword = true,
                    enabled = !loading,
                )
            }
            error?.let {
                Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
            }
            MimirPrimaryButton(
                text = when {
                    loading -> "Bekle..."
                    sent -> "Şifreyi yenile"
                    else -> "Kod gönder"
                },
                modifier = Modifier.fillMaxWidth(),
                enabled = !loading && account.isNotBlank(),
                onClick = { if (sent) reset() else request() },
            )
            if (sent && !loading) {
                MimirTextLink(text = "Kod gelmedi, yeniden gönder", onClick = { request() })
            }
        }
    }
}
