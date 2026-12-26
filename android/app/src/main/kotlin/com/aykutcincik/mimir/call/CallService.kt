package com.aykutcincik.mimir.call

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import com.aykutcincik.mimir.MainActivity
import com.aykutcincik.mimir.call.group.GroupCalls
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/** Sürmekte olan arama; birebir ve grup araması aynı bildirimi kullanır. */
data class Ongoing(
    val title: String,
    val group: Boolean,
    val muted: Boolean = false,
    val camera: Boolean = false,
    val screen: Boolean = false,
)

fun ongoingText(call: Ongoing): String {
    val parts = buildList {
        add(if (call.screen) "Ekranın paylaşılıyor" else "Aramadasın")
        if (call.camera) add("kameran açık")
        if (call.muted) add("mikrofonun kapalı")
    }
    return parts.joinToString(", ")
}

/**
 * Arama sürerken uygulama arkaya geçince mikrofon ve bağlantı kesilmesin diye. Kamera arkada zaten durur.
 * Bildirim aynı zamanda neyin açık olduğunu gösterir ve oradan kapatılabilir.
 */
class CallService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        instance = this
    }

    override fun onDestroy() {
        instance = null
        types.value = 0
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            LEAVE -> leave()
            STOP_SCREEN -> if (call?.group == true) GroupCalls.setScreen(false) else CallManager.stopScreen()
        }
        refresh()
        return START_NOT_STICKY
    }

    /** Uygulama son kullanılanlardan atılınca arama gizlice sürmesin. */
    override fun onTaskRemoved(rootIntent: Intent?) = leave()

    private fun leave() {
        if (call?.group == true) GroupCalls.leave() else CallManager.hangup()
    }

    private fun refresh() {
        val now = call
        if (now == null) {
            // startForegroundService değil startService kullanılır; öne geçmeden durmak serbesttir.
            stopSelf()
            return
        }
        val wanted = wantedTypes(now)
        val notification = notification(now)
        if (wanted == types.value && wanted != 0) {
            getSystemService(NotificationManager::class.java)?.notify(ID, notification)
            return
        }
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                startForeground(ID, notification, wanted and PRESENT.inv())
            } else {
                startForeground(ID, notification)
            }
            types.value = wanted
        } catch (e: Exception) {
            Log.w(TAG, "arama servisi öne alınamadı", e)
            // Daha önce öne geçtiyse eski türleriyle sürsün; arama bildirimsiz kalmasın.
            if (types.value == 0) stopSelf() else getSystemService(NotificationManager::class.java)?.notify(ID, notification)
        }
    }

    private fun wantedTypes(now: Ongoing): Int {
        var wanted = 0
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && allowed(Manifest.permission.RECORD_AUDIO)) {
            wanted = wanted or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && (now.screen || screenAsked)) {
            wanted = wanted or ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
        }
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) wanted else wanted or PRESENT
    }

    private fun allowed(permission: String) = ContextCompat.checkSelfPermission(this, permission) == PackageManager.PERMISSION_GRANTED

    private fun notification(now: Ongoing): Notification {
        val open = PendingIntent.getActivity(
            this, ID,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_phone_call)
            .setContentTitle(now.title.ifBlank { if (now.group) "Grup araması" else "Arama" })
            .setContentText(ongoingText(now))
            .setOngoing(true)
            .setSilent(true)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .setContentIntent(open)
        if (now.screen) builder.addAction(0, "Paylaşımı durdur", command(STOP_SCREEN))
        builder.addAction(0, if (now.group) "Aramadan ayrıl" else "Aramayı bitir", command(LEAVE))
        return builder.build()
    }

    private fun command(action: String) =
        PendingIntent.getService(this, ID, Intent(this, CallService::class.java).setAction(action), PendingIntent.FLAG_IMMUTABLE)

    companion object {
        private const val TAG = "MimirCall"
        private const val ID = 4207
        private const val CHANNEL = "mimir_group_call"
        private const val LEAVE = "leave"
        private const val STOP_SCREEN = "stopScreen"

        // Eski sürümlerde tür yoktur; servisin önde olduğu yine de bilinmeli.
        private const val PRESENT = 1 shl 30

        private var instance: CallService? = null
        private val types = MutableStateFlow(0)
        @Volatile private var call: Ongoing? = null
        @Volatile private var screenAsked = false

        /** Ana iş parçacığında çağrılır. `null` aramanın bittiğini söyler. */
        fun show(ctx: Context, now: Ongoing?) {
            if (now == call) return
            if (now?.screen == true || call?.screen == true) screenAsked = false
            call = now
            if (now == null) {
                screenAsked = false
                ctx.stopService(Intent(ctx, CallService::class.java))
                return
            }
            val running = instance
            if (running != null) running.refresh() else begin(ctx)
        }

        /** Sistem ekran yakalamaya ancak servis bu türle öne geçtikten sonra izin verir. */
        suspend fun allowScreen(ctx: Context): Boolean {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return call != null
            screenAsked = true
            begin(ctx)
            val ready = withTimeoutOrNull(5_000) {
                types.first { it and ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION != 0 }
            } != null
            if (!ready) screenAsked = false
            return ready
        }

        /** İzin alındı ama yakalama başlamadı: servis bu türde kalmasın. Ana iş parçacığında çağrılır. */
        fun forgetScreen() {
            if (!screenAsked) return
            screenAsked = false
            if (call != null) instance?.refresh()
        }

        private fun begin(ctx: Context) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                ctx.getSystemService(NotificationManager::class.java)
                    ?.createNotificationChannel(NotificationChannel(CHANNEL, "Süren arama", NotificationManager.IMPORTANCE_LOW))
            }
            // Arama ekrandayken başlar; arka plandaysa sistem izin vermez ve arama yine sürer.
            runCatching { ctx.startService(Intent(ctx, CallService::class.java)) }
                .onFailure { Log.w(TAG, "arama servisi başlatılamadı", it) }
        }
    }
}
