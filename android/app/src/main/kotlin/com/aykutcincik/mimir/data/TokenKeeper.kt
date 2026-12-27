package com.aykutcincik.mimir.data

import android.content.Context
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.crypto.DeviceRemoval
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.time.Instant

/**
 * Oturum anahtarlarının tek yenileme noktası. Yenileme anahtarı tek kullanımlıktır;
 * iki yerden birden kullanılırsa sunucu bunu çalınma sayıp bütün oturumları kapatır.
 */
object TokenKeeper {
    private const val MARGIN_SECONDS = 60L
    private val mutex = Mutex()

    fun install(context: Context) {
        val app = context.applicationContext
        AccessTokens.renew = { rejected -> (renew(app, rejected) as? ApiResult.Success)?.value?.accessToken }
    }

    /** Geçerli oturum; süresi dolmak üzereyse yenilenir. Kayıtlı oturum yoksa `null`. */
    suspend fun current(context: Context): ApiResult<SavedAuth>? {
        val saved = DataStoreTokenStorage(context).load() ?: return null
        return if (usable(saved)) ApiResult.Success(saved.also { AccessTokens.latest = it.accessToken })
        else renew(context, saved.accessToken)
    }

    suspend fun save(context: Context, auth: AuthResponse, userId: String) = mutex.withLock {
        DataStoreTokenStorage(context).save(auth, userId)
        AccessTokens.latest = auth.accessToken
    }

    suspend fun clear(context: Context) = mutex.withLock {
        DataStoreTokenStorage(context).clear()
        AccessTokens.latest = null
    }

    private suspend fun renew(context: Context, rejected: String): ApiResult<SavedAuth> = mutex.withLock {
        val storage = DataStoreTokenStorage(context)
        val saved = storage.load() ?: return@withLock ApiResult.Error(401)
        // Sırada beklerken başka biri yenilemiş olabilir.
        if (saved.accessToken != rejected && usable(saved)) {
            AccessTokens.latest = saved.accessToken
            return@withLock ApiResult.Success(saved)
        }
        when (val r = Apis.mimir().refresh(saved.refreshToken)) {
            is ApiResult.Success -> {
                storage.save(r.value, saved.userId)
                AccessTokens.latest = r.value.accessToken
                ApiResult.Success(storage.load() ?: return@withLock ApiResult.Error(401))
            }
            is ApiResult.Error -> r.also { DeviceRemoval.note(context, saved.userId, it) }
            is ApiResult.Failure -> r
        }
    }

    private fun usable(saved: SavedAuth): Boolean =
        runCatching { Instant.parse(saved.accessExpiresAt).isAfter(Instant.now().plusSeconds(MARGIN_SECONDS)) }
            .getOrDefault(false)
}
