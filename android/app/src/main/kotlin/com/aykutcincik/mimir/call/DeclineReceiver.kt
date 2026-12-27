package com.aykutcincik.mimir.call

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.aykutcincik.mimir.push.Notifications
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** Bildirimdeki "Reddet": uygulama açılmadan aramayı kapatır. */
class DeclineReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val conversationId = intent.getStringExtra(Notifications.EXTRA_CALL) ?: return
        val ctx = context.applicationContext
        Notifications.cancelIncomingCall(ctx)
        val pending = goAsync()
        CoroutineScope(Dispatchers.IO).launch {
            try {
                withTimeoutOrNull(LIMIT_MS) { CallRing.decline(ctx, conversationId) }
            } finally {
                pending.finish()
            }
        }
    }

    private companion object {
        const val LIMIT_MS = 8_000L
    }
}
