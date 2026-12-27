package com.aykutcincik.mimir.push

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import com.aykutcincik.mimir.MainActivity

object Notifications {
    const val CHANNEL_ID = "mimir_messages"
    private const val CHANNEL_NAME = "Mesajlar"
    private const val CHANNEL_DESC = "Yeni DM bildirimleri"

    const val CHANNEL_ID_CALLS = "mimir_calls"
    private const val CHANNEL_CALLS_NAME = "Sesli Aramalar"
    private const val CHANNEL_CALLS_DESC = "Gelen sesli arama bildirimleri"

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
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL_ID_CALLS, CHANNEL_CALLS_NAME, NotificationManager.IMPORTANCE_HIGH).apply {
                    description = CHANNEL_CALLS_DESC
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

    private fun incomingCallNotifId(callerUserId: String) = callerUserId.hashCode() xor 0x42

    fun cancelIncomingCall(ctx: Context, callerUserId: String) {
        runCatching {
            NotificationManagerCompat.from(ctx).cancel(incomingCallNotifId(callerUserId))
        }
    }

    fun showIncomingCall(ctx: Context, callerUserId: String, callerUsername: String) {
        ensureChannel(ctx)
        val openIntent = Intent(ctx, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
            putExtra("incoming_call_from", callerUserId)
        }
        val pi = PendingIntent.getActivity(
            ctx, incomingCallNotifId(callerUserId), openIntent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val notif = NotificationCompat.Builder(ctx, CHANNEL_ID_CALLS)
            .setSmallIcon(android.R.drawable.sym_call_incoming)
            .setContentTitle("Mimir gelen arama")
            .setContentText("@$callerUsername seni arıyor")
            .setPriority(NotificationCompat.PRIORITY_MAX)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setFullScreenIntent(pi, true)
            .setContentIntent(pi)
            .setAutoCancel(true)
            .build()
        runCatching {
            NotificationManagerCompat.from(ctx).notify(incomingCallNotifId(callerUserId), notif)
        }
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
    const val EXTRA_OPEN_CONVERSATION_ID = "open_conversation_id"
}
