package com.aykutcincik.mimir.ui.call

import android.app.Activity
import android.app.KeyguardManager
import android.content.Context
import android.os.Build
import android.view.WindowManager
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** Kilitli ekranın üstünde yalnızca çalan ya da oradan açılan arama görünür; sohbetler görünmez. */
object LockCover {
    private val _over = MutableStateFlow(false)
    /** Uygulama şu anda kilit ekranının üstünde. */
    val over: StateFlow<Boolean> = _over

    private val _call = MutableStateFlow(false)
    /** Kilit açılmadan yanıtlanan arama sürüyor. */
    val call: StateFlow<Boolean> = _call

    private var wanted = false

    private fun locked(ctx: Context) = ctx.getSystemService(KeyguardManager::class.java)?.isKeyguardLocked == true

    fun show(activity: Activity, on: Boolean) {
        wanted = on
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
            activity.setShowWhenLocked(on)
            activity.setTurnScreenOn(on)
        } else {
            @Suppress("DEPRECATION")
            val flags = WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON
            if (on) activity.window.addFlags(flags) else activity.window.clearFlags(flags)
        }
        if (on) {
            _over.value = locked(activity)
        } else if (_over.value) {
            if (locked(activity)) activity.moveTaskToBack(true) else _over.value = false
        }
    }

    /** Kullanıcı kilidi kendisi açmış olabilir. */
    fun resumed(activity: Activity) {
        val locked = locked(activity)
        if (wanted && locked) _over.value = true
        else if (_over.value && !locked) unlocked()
    }

    fun stopped() {
        if (!wanted) _over.value = false
    }

    fun answered() { _call.value = _over.value }

    /** Arama ekranından uygulamanın gerisine geçmek için önce kilit açılır. */
    fun leave(ctx: Context, then: () -> Unit) {
        val activity = ctx.activity()
        if (!_over.value || activity == null) return then()
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = activity.getSystemService(KeyguardManager::class.java) ?: return
        manager.requestDismissKeyguard(activity, object : KeyguardManager.KeyguardDismissCallback() {
            override fun onDismissSucceeded() {
                unlocked()
                then()
            }
        })
    }

    /** Arama bitti: kilitliyse uygulama geri çekilir. */
    fun finished() { _call.value = false }

    private fun unlocked() {
        _over.value = false
        _call.value = false
    }
}
