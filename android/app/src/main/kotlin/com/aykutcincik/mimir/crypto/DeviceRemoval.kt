package com.aykutcincik.mimir.crypto

import android.content.Context
import com.aykutcincik.mimir.data.ApiResult
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * Hesabın başka bir cihazı bu telefonu kaldırdı. Uygulama kapanıp açılsa da hatırlanır;
 * yerel kayıt sunucunun sözüyle silinmez, silmeyi kullanıcı seçer.
 */
object DeviceRemoval {
    private const val ERROR = "device_removed"
    private const val KEY = "removed_user"

    private val _userId = MutableStateFlow<String?>(null)
    val userId: StateFlow<String?> = _userId

    fun load(context: Context): String? = prefs(context).getString(KEY, null).also { _userId.value = it }

    /** Yanıt cihazın kaldırıldığını söylüyorsa kaydeder. */
    fun note(context: Context, userId: String, reply: ApiResult.Error) {
        if (reply.errorKey != ERROR) return
        prefs(context).edit().putString(KEY, userId).commit()
        _userId.value = userId
    }

    /** Kullanıcı istedi: bu telefondaki kimlik ve mesajlar silinir. */
    suspend fun erase(context: Context, userId: String) {
        E2ee.erase(context, userId)
        prefs(context).edit().remove(KEY).commit()
        _userId.value = null
    }

    private fun prefs(context: Context) =
        context.applicationContext.getSharedPreferences("e2ee", Context.MODE_PRIVATE)
}
