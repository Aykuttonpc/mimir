package com.aykutcincik.mimir.ui.call

import android.app.Activity
import android.app.PictureInPictureParams
import android.content.Context
import android.content.ContextWrapper
import android.content.pm.PackageManager
import android.os.Build
import android.util.Rational
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** Görüntülü arama ekranından çıkınca görüntünün küçük pencerede sürmesi. */
object Pip {
    private val _small = MutableStateFlow(false)
    /** Uygulama şu anda küçük pencerede. */
    val small: StateFlow<Boolean> = _small

    /** Küçültülecek bir görüntü ekrandaysa en-boy oranı. */
    @Volatile var shape: Rational? = null

    /** İzin penceresi de uygulamadan çıkış gibi bildirilir; o sırada küçülmemeli. */
    @Volatile var asking = false

    fun enter(activity: Activity): Boolean {
        val ratio = shape ?: return false
        if (asking || Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return false
        if (!activity.packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)) return false
        return runCatching {
            activity.enterPictureInPictureMode(PictureInPictureParams.Builder().setAspectRatio(ratio).build())
        }.getOrDefault(false)
    }

    fun changed(small: Boolean) { _small.value = small }

    /** Arama sürerken geri tuşu uygulamayı kapatmaz; görüntü varsa küçülür, yoksa arkaya geçer. */
    fun stepAside(ctx: Context) {
        val activity = ctx.activity() ?: return
        if (!enter(activity)) activity.moveTaskToBack(true)
    }
}

tailrec fun Context.activity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.activity()
    else -> null
}
