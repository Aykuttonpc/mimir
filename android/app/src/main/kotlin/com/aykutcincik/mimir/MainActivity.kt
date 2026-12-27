package com.aykutcincik.mimir

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.lifecycleScope
import com.aykutcincik.mimir.call.CallRing
import com.aykutcincik.mimir.call.group.GroupCalls
import com.aykutcincik.mimir.push.Notifications
import com.aykutcincik.mimir.ui.MimirApp
import com.aykutcincik.mimir.ui.call.LockCover
import com.aykutcincik.mimir.ui.call.Pip
import com.aykutcincik.mimir.ui.theme.MimirTheme
import com.aykutcincik.mimir.ui.theme.ThemeMode
import com.aykutcincik.mimir.ui.theme.ThemePreference
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private var night = 0

    override fun onCreate(savedInstanceState: Bundle?) {
        // Splash screen — Android 12+ native + backport
        installSplashScreen()
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        night = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
        requestNotifications()
        if (savedInstanceState == null) answer(intent)
        // Compose, ekran kapalıyken çalışmaz; kilidin üstüne çıkmak ondan bağımsız olmalı.
        lifecycleScope.launch {
            combine(CallRing.calls, LockCover.call) { calls, call -> calls.isNotEmpty() || call }
                .distinctUntilChanged().collect { LockCover.show(this@MainActivity, it) }
        }
        setContent {
            val ctx = LocalContext.current
            val themePref = remember { ThemePreference(ctx) }
            val mode by themePref.mode.collectAsState(initial = ThemeMode.System)

            MimirTheme(themeMode = mode) {
                Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    MimirApp()
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        answer(intent)
    }

    private fun answer(intent: Intent?) {
        intent?.getStringExtra(Notifications.EXTRA_CALL)?.let(CallRing::answerFromNotification)
    }

    override fun onResume() {
        super.onResume()
        LockCover.resumed(this)
        com.aykutcincik.mimir.crypto.MessageBox.setForeground(true)
        Pip.asking = false
    }

    override fun onPause() {
        com.aykutcincik.mimir.crypto.MessageBox.setForeground(false)
        super.onPause()
    }

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        Pip.enter(this)
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        Pip.changed(isInPictureInPictureMode)
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        val now = newConfig.uiMode and Configuration.UI_MODE_NIGHT_MASK
        if (now != night) {
            night = now
            enableEdgeToEdge()
        }
    }

    // Kullanıcı görmeden kamera açık kalmaz; ekran paylaşımı ise asıl arkadayken işe yarar.
    override fun onStop() {
        super.onStop()
        LockCover.stopped()
        if (isChangingConfigurations) return
        val view = GroupCalls.state.value?.call?.view
        if (view?.camera != true && view?.cameraPending != true) return
        GroupCalls.setCamera(false)
        GroupCalls.notice("Uygulama arkaya geçince kameran kapandı.")
    }

    override fun onDestroy() {
        if (isFinishing) GroupCalls.leave()
        super.onDestroy()
    }

    // Mikrofon ve kamera izni, arama ya da kamera açılırken istenir.
    private fun requestNotifications() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return
        ActivityCompat.requestPermissions(this, arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1001)
    }
}
