package com.aykutcincik.mimir.ui.call

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.PackageManager
import android.media.projection.MediaProjectionManager
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat

const val NO_MICROPHONE = "Arama için mikrofon izni gerekiyor. Telefonun ayarlarından Mimir'e izin verebilirsin."
const val NO_CAMERA = "Kamera izni verilmedi. Telefonun ayarlarından Mimir'e izin verebilirsin."

/** İzin varsa işi hemen yapan, yoksa önce soran işlev. İzin yalnızca gerektiği anda istenir. */
@Composable
fun rememberPermitted(permission: String, refused: String): (work: () -> Unit) -> Unit {
    val ctx = LocalContext.current
    var waiting by remember { mutableStateOf<(() -> Unit)?>(null) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        val work = waiting
        waiting = null
        if (granted) work?.invoke() else Toast.makeText(ctx, refused, Toast.LENGTH_LONG).show()
    }
    return remember(launcher, ctx) {
        { work ->
            if (ContextCompat.checkSelfPermission(ctx, permission) == PackageManager.PERMISSION_GRANTED) {
                work()
            } else {
                waiting = work
                Pip.asking = true
                launcher.launch(permission)
            }
        }
    }
}

/** Sistemin "ekranını paylaş" penceresini açar; kullanıcı onaylarsa izin [onAllowed]'a verilir. */
@Composable
fun rememberScreenAsk(onAllowed: (Intent) -> Unit): () -> Unit {
    val ctx = LocalContext.current
    val allowed by rememberUpdatedState(onAllowed)
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        val permission = result.data
        if (result.resultCode == Activity.RESULT_OK && permission != null) allowed(permission)
    }
    return remember(launcher, ctx) {
        {
            val manager = ctx.getSystemService(MediaProjectionManager::class.java)
            Pip.asking = true
            try {
                launcher.launch(manager.createScreenCaptureIntent())
            } catch (e: ActivityNotFoundException) {
                Pip.asking = false
                Toast.makeText(ctx, "Bu telefon ekran paylaşımını desteklemiyor.", Toast.LENGTH_LONG).show()
            }
        }
    }
}
