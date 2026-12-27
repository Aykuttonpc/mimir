package com.aykutcincik.mimir.push

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import com.aykutcincik.mimir.MainActivity
import com.aykutcincik.mimir.call.DeclineReceiver
import com.aykutcincik.mimir.call.RingBook
import com.aykutcincik.mimir.call.RingingCall

object Notifications {
    const val CHANNEL_ID = "mimir_messages"
    private const val CHANNEL_NAME = "Mesajlar"
    private const val CHANNEL_DESC = "Yeni DM bildirimleri"

    // Kanalın ayarı sonradan değiştirilemez; titreşim yeni kanalla geldi.
    const val CHANNEL_ID_CALLS = "mimir_ring"
    private const val OLD_CHANNEL_CALLS = "mimir_calls"
    private const val CHANNEL_CALLS_NAME = "Gelen aramalar"
    private const val CHANNEL_CALLS_DESC = "Bir arkadaşın aradığında çalar"

    fun ensureChannel(ctx: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val nm = ctx.getSystemService(NotificationManager::class.java) ?: return
        if (nm.getNotificationChannel(CHANNEL_ID) == null) {
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL_ID, CHANNEL_NAME, NotificationManager.IMPORTANCE_HIGH).apply {
                    description = CHANNEL_DESC
                }
            )
        }
        if (nm.getNotificationChannel(CHANNEL_ID_CALLS) == null) {
            nm.deleteNotificationChannel(OLD_CHANNEL_CALLS)
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL_ID_CALLS, CHANNEL_CALLS_NAME, NotificationManager.IMPORTANCE_HIGH).apply {
                    description = CHANNEL_CALLS_DESC
                    enableVibration(true)
                    setSound(
                        android.media.RingtoneManager.getDefaultUri(android.media.RingtoneManager.TYPE_RINGTONE),
                        android.media.AudioAttributes.Builder()
                            .setUsage(android.media.AudioAttributes.USAGE_NOTIFICATION_RINGTONE)
                            .setContentType(android.media.AudioAttributes.CONTENT_TYPE_SONIFICATION)
                            .build()
                    )
                }
            )
        }
    }

    fun cancelIncomingCall(ctx: Context) {
        runCatching { NotificationManagerCompat.from(ctx).cancel(CALL_ID) }
    }

    /** Gelen arama: kilitli telefonda ekranı açar, açıkken üstten iner. Zil, bildirim kalkana dek çalar. */
    fun showIncomingCall(ctx: Context, call: RingingCall) {
        ensureChannel(ctx)
        val open = openCall(ctx, CALL_ID, null)
        val decline = PendingIntent.getBroadcast(
            ctx, CALL_ID, Intent(ctx, DeclineReceiver::class.java).putExtra(EXTRA_CALL, call.conversationId),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val notif = NotificationCompat.Builder(ctx, CHANNEL_ID_CALLS)
            .setSmallIcon(android.R.drawable.sym_call_incoming)
            .setContentTitle("${call.caller} seni arıyor")
            .setContentText("Mimir araması")
            .setPriority(NotificationCompat.PRIORITY_MAX)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setFullScreenIntent(open, true)
            .setContentIntent(open)
            .addAction(0, "Reddet", decline)
            .addAction(0, "Aç", openCall(ctx, CALL_ID + 1, call.conversationId))
            .setOngoing(true)
            // Süreç durdurulursa zili susturacak kimse kalmaz.
            .setTimeoutAfter(RingBook.RING_MS)
            .build()
        notif.flags = notif.flags or Notification.FLAG_INSISTENT
        runCatching { NotificationManagerCompat.from(ctx).notify(CALL_ID, notif) }
    }

    fun showMissedCall(ctx: Context, call: RingingCall) {
        ensureChannel(ctx)
        val id = call.conversationId.hashCode() xor 0x42
        val notif = NotificationCompat.Builder(ctx, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.sym_call_missed)
            .setContentTitle("Cevapsız arama")
            .setContentText("${call.caller} seni aradı")
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setCategory(NotificationCompat.CATEGORY_MISSED_CALL)
            .setAutoCancel(true)
            .setContentIntent(openCall(ctx, id, null))
            .build()
        runCatching { NotificationManagerCompat.from(ctx).notify(id, notif) }
    }

    /** [answer]: açılınca hemen katılınacak aramanın sohbeti. */
    private fun openCall(ctx: Context, id: Int, answer: String?): PendingIntent {
        val intent = Intent(ctx, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        if (answer != null) intent.putExtra(EXTRA_CALL, answer)
        return PendingIntent.getActivity(ctx, id, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }

    // ADR-017: 2-aşamalı bildirim. Title = senderUsername (FCM payload'dan, hızlı),
    // text = mesaj önizlemesi (mobile API'den çekildikten sonra update).
    // İçerik FCM'e gitmediği için Google sadece "Mimir push var" görür, mesajı görmez.
    // Sprint #14: notification id'si conversationId hash'i; tap → bu conv açılır.
    fun showNewMessage(
        ctx: Context,
        conversationId: String,
        senderUsername: String,
        contentPreview: String? = null,
    ) {
        ensureChannel(ctx)

        val openIntent = Intent(ctx, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
            putExtra(EXTRA_OPEN_CONVERSATION_ID, conversationId)
        }
        val pi = PendingIntent.getActivity(
            ctx, conversationId.hashCode(), openIntent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )

        val title = senderUsername.ifBlank { "Mimir" }
        val text = contentPreview?.takeIf { it.isNotBlank() } ?: "Yeni mesajın var"

        val notif = NotificationCompat.Builder(ctx, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.ic_dialog_email)
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(text))
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setAutoCancel(true)
            .setContentIntent(pi)
            .build()

        runCatching {
            NotificationManagerCompat.from(ctx).notify(conversationId.hashCode(), notif)
        }
    }

    /** Mola ve odak bildirimi. Kanalı ayrıdır: mesajlar sessizken de çalsın ya da tek başına kapatılabilsin. */
    fun showRoomNotice(ctx: Context, conversationId: String, title: String, text: String) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            ctx.getSystemService(NotificationManager::class.java)?.createNotificationChannel(
                NotificationChannel(CHANNEL_ID_ROOM, "Pomodoro", NotificationManager.IMPORTANCE_HIGH).apply {
                    description = "Mola başladı, odak başladı, oturum planı ve zamanı gelen işler"
                    enableVibration(true)
                }
            )
        }
        val id = conversationId.hashCode() xor 0x25
        val pi = PendingIntent.getActivity(
            ctx, id,
            Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val notif = NotificationCompat.Builder(ctx, CHANNEL_ID_ROOM)
            .setSmallIcon(android.R.drawable.ic_popup_reminder)
            .setContentTitle(title.ifBlank { "Pomodoro" })
            .setContentText(text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(text))
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setDefaults(NotificationCompat.DEFAULT_ALL)
            .setSilent(ctx.getSharedPreferences(ROOM_PREFS, Context.MODE_PRIVATE).getBoolean("silent", false))
            .setAutoCancel(true)
            .setContentIntent(pi)
            .build()
        runCatching { NotificationManagerCompat.from(ctx).notify(id, notif) }
    }

    /** Odadaki 🔔 düğmesi; uygulama arkadayken de geçerli olsun. */
    fun setRoomSilent(ctx: Context, silent: Boolean) {
        ctx.getSharedPreferences(ROOM_PREFS, Context.MODE_PRIVATE).edit().putBoolean("silent", silent).apply()
    }

    private const val ROOM_PREFS = "mimir_room"
    const val CHANNEL_ID_ROOM = "mimir_pomodoro"
    const val EXTRA_CALL = "call_conversation_id"
    private const val CALL_ID = 4210
    const val EXTRA_OPEN_CONVERSATION_ID = "open_conversation_id"
}
