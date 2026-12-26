package com.aykutcincik.mimir.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import com.aykutcincik.mimir.ui.components.MimirSecondaryButton
import com.aykutcincik.mimir.ui.components.WellPicture
import androidx.compose.ui.unit.dp

@Composable
fun PendingScreen(
    username: String,
    onBack: () -> Unit,
) {
    Column(
        modifier = Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        WellPicture(size = 144.dp)
        Spacer(Modifier.height(16.dp))
        Text(
            text = "Hesabın bekleme listesinde",
            style = MaterialTheme.typography.headlineMedium,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(16.dp))
        Text(
            text = "Merhaba $username, kaydın admin onayı bekliyor. Onay sonrası tekrar giriş yapabilirsin.",
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(32.dp))
        MimirSecondaryButton(text = "Giriş ekranına dön", onClick = onBack)
    }
}
