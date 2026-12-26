package com.aykutcincik.mimir.data

import io.ktor.client.HttpClient
import io.ktor.client.call.body
import io.ktor.client.engine.okhttp.OkHttp
import io.ktor.client.plugins.contentnegotiation.ContentNegotiation
import io.ktor.client.plugins.defaultRequest
import io.ktor.client.request.delete
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.request.parameter
import io.ktor.client.request.post
import io.ktor.client.request.put
import io.ktor.client.request.setBody
import io.ktor.client.statement.HttpResponse
import io.ktor.http.ContentType
import io.ktor.http.HttpHeaders
import io.ktor.http.contentType
import io.ktor.serialization.kotlinx.json.json
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

@Serializable
data class RegisterCryptoDeviceRequest(
    @SerialName("curve25519") val curve25519: String,
    @SerialName("ed25519") val ed25519: String,
    @SerialName("label") val label: String,
    @SerialName("signature") val signature: String,
)

@Serializable
data class OneTimeKeyDto(
    @SerialName("keyId") val keyId: String,
    @SerialName("key") val key: String,
    @SerialName("signature") val signature: String,
)

@Serializable
data class UploadOneTimeKeysRequest(@SerialName("keys") val keys: List<OneTimeKeyDto>)

@Serializable
data class OwnCryptoDeviceDto(
    @SerialName("deviceId") val deviceId: String,
    @SerialName("curve25519") val curve25519: String,
    @SerialName("ed25519") val ed25519: String,
    @SerialName("oneTimeKeyCount") val oneTimeKeyCount: Int = 0,
    @SerialName("hasFallbackKey") val hasFallbackKey: Boolean = false,
)

@Serializable
data class CryptoDeviceDto(
    @SerialName("deviceId") val deviceId: String,
    @SerialName("userId") val userId: String,
    @SerialName("curve25519") val curve25519: String,
    @SerialName("ed25519") val ed25519: String,
    @SerialName("label") val label: String = "",
    @SerialName("signature") val signature: String,
    @SerialName("approvedBy") val approvedBy: DeviceApprovalDto? = null,
)

/** Bir cihazın, aynı hesabın daha önce bilinen cihazınca imzalanmış onayı. */
@Serializable
data class DeviceApprovalDto(
    @SerialName("ed25519") val ed25519: String,
    @SerialName("signature") val signature: String,
)

@Serializable
data class ClaimedDeviceKeyDto(
    @SerialName("deviceId") val deviceId: String,
    @SerialName("curve25519") val curve25519: String,
    @SerialName("ed25519") val ed25519: String,
    @SerialName("oneTimeKey") val oneTimeKey: OneTimeKeyDto? = null,
    @SerialName("isFallback") val isFallback: Boolean = false,
)

/** Uçtan uca şifreleme anahtar rehberi (ADR-024). Sunucu yalnızca açık anahtar taşır. */
class KeysApi(
    private val accessToken: String,
    baseUrl: String = MimirApi.DEFAULT_BASE_URL,
    private val appVersion: String = "0.0.0",
    private val appPlatform: String = "android",
    private val onVersionGate: () -> Unit = {},
) {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    private val client: HttpClient = HttpClient(OkHttp) {
        expectSuccess = false
        defaultRequest {
            url(baseUrl.trimEnd('/') + "/")
            contentType(ContentType.Application.Json)
            header(HttpHeaders.Authorization, "Bearer $accessToken")
            header("X-App-Version", appVersion)
            header("X-App-Platform", appPlatform)
        }
        install(ContentNegotiation) { json(this@KeysApi.json) }
    }.withTokenRenewal()

    suspend fun registerDevice(req: RegisterCryptoDeviceRequest): ApiResult<OwnCryptoDeviceDto> =
        call { parse(client.post("api/keys/devices") { setBody(req) }) }

    suspend fun approveDevice(deviceId: String, approval: DeviceApprovalDto): ApiResult<Unit> =
        call { empty(client.post("api/keys/devices/$deviceId/approval") { setBody(approval) }) }

    suspend fun removeDevice(deviceId: String): ApiResult<Unit> =
        call { empty(client.delete("api/keys/devices/$deviceId")) }

    suspend fun uploadOneTimeKeys(deviceId: String, keys: List<OneTimeKeyDto>): ApiResult<Unit> =
        call { empty(client.post("api/keys/devices/$deviceId/one-time-keys") { setBody(UploadOneTimeKeysRequest(keys)) }) }

    suspend fun setFallbackKey(deviceId: String, key: OneTimeKeyDto): ApiResult<Unit> =
        call { empty(client.put("api/keys/devices/$deviceId/fallback-key") { setBody(key) }) }

    suspend fun userDevices(userId: String): ApiResult<List<CryptoDeviceDto>> =
        call { parse(client.get("api/keys/users/$userId/devices")) }

    suspend fun claim(userId: String, deviceId: String): ApiResult<List<ClaimedDeviceKeyDto>> =
        call { parse(client.post("api/keys/users/$userId/claim") { parameter("deviceId", deviceId) }) }

    private suspend fun <T> call(block: suspend () -> ApiResult<T>): ApiResult<T> =
        try { block() } catch (e: Exception) { ApiResult.Failure(e) }

    private suspend inline fun <reified Resp> parse(resp: HttpResponse): ApiResult<Resp> {
        if (resp.status.value == 426) onVersionGate()
        return if (resp.status.value in 200..299) ApiResult.Success(resp.body())
        else ApiResult.Error(resp.status.value, runCatching { resp.body<ApiErrorBody>().error }.getOrNull())
    }

    private suspend fun empty(resp: HttpResponse): ApiResult<Unit> {
        if (resp.status.value == 426) onVersionGate()
        return if (resp.status.value in 200..299) ApiResult.Success(Unit)
        else ApiResult.Error(resp.status.value, runCatching { resp.body<ApiErrorBody>().error }.getOrNull())
    }

    fun close() { client.close() }
}
