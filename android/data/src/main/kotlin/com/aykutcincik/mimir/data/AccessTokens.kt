package com.aykutcincik.mimir.data

import io.ktor.client.HttpClient
import io.ktor.client.plugins.HttpSend
import io.ktor.client.plugins.plugin
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode

/** Erişim anahtarı kısa ömürlüdür; açık istemciler burada tutulan en yenisini kullanır. */
object AccessTokens {
    @Volatile var latest: String? = null

    /** Reddedilen anahtarı alır, yenisini döner; yenilenemiyorsa `null`. */
    @Volatile var renew: (suspend (rejected: String) -> String?)? = null
}

/** Süresi dolmuş anahtarla reddedilen isteği bir kez yenileyip tekrar dener. */
internal fun HttpClient.withTokenRenewal(): HttpClient = apply {
    plugin(HttpSend).intercept { request ->
        AccessTokens.latest?.let { request.headers[HttpHeaders.Authorization] = "Bearer $it" }
        val used = request.headers[HttpHeaders.Authorization]?.removePrefix("Bearer ")
        val first = execute(request)
        if (first.response.status != HttpStatusCode.Unauthorized || used == null) return@intercept first
        val fresh = AccessTokens.renew?.invoke(used) ?: return@intercept first
        request.headers[HttpHeaders.Authorization] = "Bearer $fresh"
        execute(request)
    }
}
