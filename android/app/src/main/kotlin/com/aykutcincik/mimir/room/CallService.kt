package com.aykutcincik.mimir.room

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import com.aykutcincik.mimir.MainActivity

/** Grup araması sürerken uygulama arkaya geçince mikrofon ve bağlantı kesilmesin diye. */
class CallService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == LEAVE) RoomHost.leaveCall()
        val call = RoomHost.voice.value
        if (!call.active) {
            stopSelf()
            return START_NOT_STICKY
        }
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                startForeground(ID, notification(call), ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
            } else {
                startForeground(ID, notification(call))
            }
        } catch (e: Exception) {
            Log.w("MimirRoom", "arama servisi öne alınamadı", e)
            stopSelf()
        }
        return START_NOT_STICKY
    }

    private fun notification(call: RoomHost.Voice) = NotificationCompat.Builder(this, CHANNEL)
        .setSmallIcon(android.R.drawable.stat_sys_phone_call)
        .setContentTitle(call.title.ifBlank { "Grup araması" })
        .setContentText(if (call.muted) "Aramadasın, mikrofonun kapalı" else "Aramadasın")
        .setOngoing(true)
        .setSilent(true)
        .setCategory(NotificationCompat.CATEGORY_CALL)
        .setContentIntent(
            PendingIntent.getActivity(
                this, ID,
                Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE,
            ),
        )
        .addAction(
            0, "Aramadan ayrıl",
            PendingIntent.getService(this, ID, Intent(this, CallService::class.java).setAction(LEAVE), PendingIntent.FLAG_IMMUTABLE),
        )
        .build()

    companion object {
        private const val ID = 4207
        private const val CHANNEL = "mimir_group_call"
        private const val LEAVE = "leave"

        fun start(ctx: Context) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                ctx.getSystemService(NotificationManager::class.java)
                    ?.createNotificationChannel(NotificationChannel(CHANNEL, "Süren grup araması", NotificationManager.IMPORTANCE_LOW))
            }
            // Arama ekrandayken başlar; arka plandaysa sistem izin vermez ve arama yine sürer.
            runCatching { ctx.startService(Intent(ctx, CallService::class.java)) }
                .onFailure { Log.w("MimirRoom", "arama servisi başlatılamadı", it) }
        }

        fun stop(ctx: Context) {
            ctx.stopService(Intent(ctx, CallService::class.java))
        }
    }
}
