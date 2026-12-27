package com.aykutcincik.mimir

import com.aykutcincik.mimir.data.AdminApi
import com.aykutcincik.mimir.data.CallApi
import com.aykutcincik.mimir.data.FriendsApi
import com.aykutcincik.mimir.data.KeysApi
import com.aykutcincik.mimir.data.MessagingApi
import com.aykutcincik.mimir.data.MimirApi
import com.aykutcincik.mimir.data.PushApi
import com.aykutcincik.mimir.data.RoomApi
import com.aykutcincik.mimir.util.VersionGate

/**
 * Tek noktadan API client factory — `BuildConfig.VERSION_NAME`'i her API'ye taşır.
 * ADR-015 (force update gate): client `X-App-Version` header'ını her isteğe ekler.
 *
 * Screen'lar `Apis.mimir()`, `Apis.admin(token)`, `Apis.messaging(token)` çağırarak
 * sürüm parametre belirtmek zorunda kalmaz.
 */
object Apis {
    private val version: String get() = BuildConfig.VERSION_NAME
    private const val PLATFORM = "android"

    /** Bu cihazın rehberdeki kimliği; bilinmeden bekleyen mesaj istenmez, öteki cihazlarınki de gelirdi. */
    @Volatile var deviceId: String? = null

    /** Cihaz sınamaları yerel sahte sunucuya çevirir; uygulama hiç değiştirmez. */
    @Volatile internal var baseUrl: String = MimirApi.DEFAULT_BASE_URL

    private val onGate: () -> Unit = { VersionGate.trigger() }

    fun mimir() = MimirApi(appVersion = version, appPlatform = PLATFORM, onVersionGate = onGate, baseUrl = baseUrl)
    fun admin(token: String) = AdminApi(accessToken = token, appVersion = version, appPlatform = PLATFORM, onVersionGate = onGate, baseUrl = baseUrl)
    fun messaging(token: String) = MessagingApi(
        accessToken = token, appVersion = version, appPlatform = PLATFORM, onVersionGate = onGate, baseUrl = baseUrl, deviceId = { deviceId },
    )
    fun friends(token: String) = FriendsApi(
        accessToken = token, appVersion = version, appPlatform = PLATFORM, onVersionGate = onGate, baseUrl = baseUrl, deviceId = { deviceId },
    )
    fun push(token: String) = PushApi(accessToken = token, appVersion = version, appPlatform = PLATFORM, onVersionGate = onGate, baseUrl = baseUrl)
    fun keys(token: String) = KeysApi(accessToken = token, appVersion = version, appPlatform = PLATFORM, onVersionGate = onGate, baseUrl = baseUrl)
    fun room(token: String) = RoomApi(accessToken = token, appVersion = version, appPlatform = PLATFORM, onVersionGate = onGate, baseUrl = baseUrl)
    /** Grup şifrelemesi; sunucu isteği yapan cihazı da bilmelidir. */
    fun groups(token: String) = RoomApi(
        accessToken = token, appVersion = version, appPlatform = PLATFORM, onVersionGate = onGate, baseUrl = baseUrl, deviceId = { deviceId },
    )
    fun call(token: String) = CallApi(accessToken = token, appVersion = version, appPlatform = PLATFORM, onVersionGate = onGate, baseUrl = baseUrl)
}
