package com.aykutcincik.mimir.ui

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.FriendCodeDto
import com.aykutcincik.mimir.data.FriendsApi
import com.aykutcincik.mimir.ui.components.MimirPrimaryButton
import com.aykutcincik.mimir.ui.components.MimirSecondaryButton
import com.aykutcincik.mimir.ui.components.MimirTopBar
import com.aykutcincik.mimir.ui.components.mimirFieldColors
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Composable
fun AddFriendScreen(
    accessToken: String,
    onBack: () -> Unit,
    onRequestSent: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val api = remember(accessToken) { Apis.friends(accessToken) }

    var loading by remember { mutableStateOf(false) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var successText by remember { mutableStateOf<String?>(null) }

    var qr by remember { mutableStateOf<Bitmap?>(null) }
    var codeInput by remember { mutableStateOf("") }
    var key by remember { mutableStateOf("") }

    fun begin() { loading = true; errorText = null; successText = null }

    fun redeem(raw: String) {
        val code = extractFriendCode(raw)
        if (code.length < 20) { errorText = "Geçerli bir kod ya da bağlantı gir."; return }
        begin()
        scope.launch {
            when (val r = api.redeemCode(code)) {
                is ApiResult.Success -> {
                    successText = if (r.value.status == "Friends")
                        "@${r.value.username} artık arkadaşın."
                    else
                        "İstek gönderildi: @${r.value.username} (onayını bekliyor)"
                    codeInput = ""
                    delay(1200)
                    onRequestSent()
                }
                is ApiResult.Error -> errorText = when (r.errorKey) {
                    "code_invalid_or_expired" -> "Kod geçersiz ya da süresi dolmuş."
                    "cannot_friend_self" -> "Kendi kodunu kullanamazsın."
                    "already_friends" -> "Bu kişi zaten arkadaşın."
                    else -> if (r.code == 429) "Çok fazla deneme. Biraz bekle."
                    else "Kod kullanılamadı (HTTP ${r.code}${r.errorKey?.let { " — $it" } ?: ""})."
                }
                is ApiResult.Failure -> errorText = "Bağlantı hatası: ${r.cause.message}"
            }
            loading = false
        }
    }

    Scaffold(topBar = { MimirTopBar(title = "Arkadaş Ekle", onBack = onBack) }) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.Top,
        ) {
            SectionTitle(
                "Kendi kodum",
                "Yan yanaysanız QR'ı okutun, anında arkadaş olursunuz. Uzaktaysa bağlantı gönder; kullandığında sana istek düşer.",
            )
            Spacer(Modifier.height(16.dp))
            Row(
                modifier = Modifier.height(IntrinsicSize.Min),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                MimirSecondaryButton(
                    text = "QR göster",
                    modifier = Modifier.weight(1f).fillMaxHeight(),
                    enabled = !loading,
                    onClick = {
                        begin()
                        scope.createCode(api, "Qr", { errorText = it; loading = false }) { dto ->
                            qr = renderQr(dto.url)
                            loading = false
                        }
                    },
                )
                MimirSecondaryButton(
                    text = "Bağlantı paylaş",
                    modifier = Modifier.weight(1f).fillMaxHeight(),
                    enabled = !loading,
                    onClick = {
                        begin()
                        scope.createCode(api, "Link", { errorText = it; loading = false }) { dto ->
                            shareLink(context, dto.url)
                            loading = false
                        }
                    },
                )
            }
            qr?.let { bmp ->
                Spacer(Modifier.height(16.dp))
                Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                    // Koyu temada da okunabilsin diye QR her zaman beyaz zeminde.
                    Image(
                        bitmap = bmp.asImageBitmap(),
                        contentDescription = "Arkadaş kodu QR",
                        modifier = Modifier
                            .size(240.dp)
                            .background(Color.White, RoundedCornerShape(14.dp))
                            .padding(12.dp),
                    )
                }
                Spacer(Modifier.height(8.dp))
                Text(
                    "Kod tek kullanımlık ve kısa süre geçerli. Yeni QR üretirsen eskisi geçersiz olur.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            SectionDivider()
            SectionTitle("Kod kullan", "Arkadaşının QR'ını okut ya da gönderdiği bağlantıyı yapıştır.")
            Spacer(Modifier.height(16.dp))
            MimirPrimaryButton(
                text = "QR okut",
                modifier = Modifier.fillMaxWidth(),
                enabled = !loading,
                onClick = {
                    errorText = null; successText = null
                    val options = GmsBarcodeScannerOptions.Builder()
                        .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
                        .build()
                    GmsBarcodeScanning.getClient(context, options).startScan()
                        .addOnSuccessListener { it.rawValue?.let(::redeem) }
                        .addOnFailureListener { errorText = "QR okuyucu açılamadı: ${it.message}" }
                },
            )
            Spacer(Modifier.height(12.dp))
            OutlinedTextField(
                value = codeInput,
                onValueChange = { codeInput = it.trim(); errorText = null; successText = null },
                label = { Text("Bağlantı ya da kod") },
                singleLine = true,
                enabled = !loading,
                colors = mimirFieldColors(),
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(12.dp))
            MimirSecondaryButton(
                text = "Kodu kullan",
                modifier = Modifier.fillMaxWidth(),
                enabled = !loading && codeInput.isNotBlank(),
                onClick = { redeem(codeInput) },
            )

            if (errorText != null) {
                Spacer(Modifier.height(12.dp))
                Text(errorText!!, color = MaterialTheme.colorScheme.error)
            }
            if (successText != null) {
                Spacer(Modifier.height(12.dp))
                Text(successText!!, color = MaterialTheme.colorScheme.tertiary)
            }

            SectionDivider()
            SectionTitle(
                "Arkadaşlık anahtarı",
                "Kişinin profilindeki 12 karakterli kalıcı anahtarla istek gönder.",
            )
            Spacer(Modifier.height(16.dp))
            OutlinedTextField(
                value = key,
                onValueChange = { key = it.trim(); errorText = null; successText = null },
                label = { Text("Arkadaşlık anahtarı") },
                singleLine = true,
                enabled = !loading,
                colors = mimirFieldColors(),
                modifier = Modifier.fillMaxWidth(),
                textStyle = MaterialTheme.typography.bodyLarge.copy(fontFamily = FontFamily.Monospace),
            )
            Spacer(Modifier.height(12.dp))
            MimirSecondaryButton(
                text = if (loading) "Gönderiliyor..." else "İstek gönder",
                modifier = Modifier.fillMaxWidth(),
                enabled = !loading && key.isNotBlank(),
                onClick = {
                    val k = key.trim()
                    if (k.length < 6) { errorText = "Geçerli bir anahtar gir."; return@MimirSecondaryButton }
                    begin()
                    scope.launch {
                        when (val r = api.sendRequest(k)) {
                            is ApiResult.Success -> {
                                successText = "İstek gönderildi: @${r.value.otherUsername} (onayını bekliyor)"
                                key = ""
                                delay(1200)
                                onRequestSent()
                            }
                            is ApiResult.Error -> {
                                errorText = when (r.errorKey) {
                                    "friend_key_not_found" -> "Bu anahtara sahip kullanıcı bulunamadı."
                                    "cannot_friend_self" -> "Kendi anahtarınla istek gönderemezsin."
                                    "already_friends" -> "Bu kişi zaten arkadaşın."
                                    "request_already_pending" -> "Zaten bekleyen bir isteğin var."
                                    else -> "İstek gönderilemedi (HTTP ${r.code}${r.errorKey?.let { " — $it" } ?: ""})."
                                }
                            }
                            is ApiResult.Failure -> errorText = "Bağlantı hatası: ${r.cause.message}"
                        }
                        loading = false
                    }
                },
            )
        }
    }
}

@Composable
private fun SectionTitle(title: String, body: String) {
    Text(title, style = MaterialTheme.typography.titleMedium)
    Spacer(Modifier.height(4.dp))
    Text(body, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

@Composable
private fun SectionDivider() {
    Spacer(Modifier.height(24.dp))
    HorizontalDivider()
    Spacer(Modifier.height(24.dp))
}

private fun CoroutineScope.createCode(
    api: FriendsApi,
    kind: String,
    onError: (String) -> Unit,
    onCode: (FriendCodeDto) -> Unit,
) = launch {
    when (val r = api.createCode(kind)) {
        is ApiResult.Success -> onCode(r.value)
        is ApiResult.Error -> onError(
            when {
                r.errorKey == "too_many_active_codes" -> "Çok fazla etkin bağlantın var. Biraz bekle."
                r.code == 429 -> "Çok sık kod ürettin. Biraz bekle."
                else -> "Kod üretilemedi (HTTP ${r.code}${r.errorKey?.let { " — $it" } ?: ""})."
            },
        )
        is ApiResult.Failure -> onError("Bağlantı hatası: ${r.cause.message}")
    }
}

// QR ve bağlantı ".../a/<kod>" taşır; düz kod yapıştırılırsa olduğu gibi kullanılır.
internal fun extractFriendCode(raw: String): String =
    raw.trim().substringBefore('?').substringBefore('#').trimEnd('/').substringAfterLast('/')

private fun renderQr(content: String, sizePx: Int = 720): Bitmap {
    val matrix = QRCodeWriter().encode(
        content, BarcodeFormat.QR_CODE, sizePx, sizePx, mapOf(EncodeHintType.MARGIN to 1),
    )
    val pixels = IntArray(sizePx * sizePx) { i ->
        if (matrix[i % sizePx, i / sizePx]) android.graphics.Color.BLACK else android.graphics.Color.WHITE
    }
    return Bitmap.createBitmap(pixels, sizePx, sizePx, Bitmap.Config.RGB_565)
}

private fun shareLink(context: Context, url: String) {
    val send = Intent(Intent.ACTION_SEND).apply {
        type = "text/plain"
        putExtra(Intent.EXTRA_TEXT, "Mimir'de beni ekle: $url")
    }
    context.startActivity(Intent.createChooser(send, "Bağlantıyı paylaş"))
}
