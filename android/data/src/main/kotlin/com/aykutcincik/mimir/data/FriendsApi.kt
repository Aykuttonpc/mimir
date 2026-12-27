package com.aykutcincik.mimir.data

import io.ktor.client.HttpClient
import io.ktor.client.call.body
import io.ktor.client.engine.okhttp.OkHttp
import io.ktor.client.plugins.HttpResponseValidator
import io.ktor.client.plugins.contentnegotiation.ContentNegotiation
import io.ktor.client.plugins.defaultRequest
import io.ktor.client.request.delete
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.request.patch
import io.ktor.client.request.post
import io.ktor.client.request.put
import io.ktor.client.request.setBody
import io.ktor.client.statement.HttpResponse
import io.ktor.http.ContentType
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.http.contentType
import io.ktor.serialization.kotlinx.json.json
import kotlinx.serialization.json.Json

// ADR-016 — Me + Friends endpoint'leri tek client. Token-bound çağrılar.
class FriendsApi(
    private val accessToken: String,
    baseUrl: String = MimirApi.DEFAULT_BASE_URL,
    private val appVersion: String = "0.0.0",
    private val appPlatform: String = "android",
    private val onVersionGate: () -> Unit = {},
    private val deviceId: () -> String? = { null },
) {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true; encodeDefaults = false }

    private val client: HttpClient = HttpClient(OkHttp) {
        expectSuccess = false
        defaultRequest {
            url(baseUrl.trimEnd('/') + "/")
            contentType(ContentType.Application.Json)
            header(HttpHeaders.Authorization, "Bearer $accessToken")
            header("X-App-Version", appVersion)
            header("X-App-Platform", appPlatform)
            deviceId()?.let { header("X-Device-Id", it) }
        }
        install(ContentNegotiation) { json(this@FriendsApi.json) }
        HttpResponseValidator {
            validateResponse { response ->
                if (response.status.value == 426) onVersionGate()
            }
        }
    }.withTokenRenewal()

    // ─────────── /me ───────────

    suspend fun me(): ApiResult<MeDto> = runCatching {
        val r: HttpResponse = client.get("api/me")
        parseResult<MeDto>(r)
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun updatePrivacy(req: UpdatePrivacyRequest): ApiResult<Unit> = runCatching {
        val r: HttpResponse = client.patch("api/me/privacy") { setBody(req) }
        if (r.status.value in 200..299) ApiResult.Success(Unit) else ApiResult.Error(r.status.value, null)
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun regenerateFriendKey(): ApiResult<FriendKeyDto> = runCatching {
        val r: HttpResponse = client.post("api/me/regenerate-friend-key")
        parseResult<FriendKeyDto>(r)
    }.getOrElse { ApiResult.Failure(it) }

    // ─────────── /friends ───────────

    suspend fun listFriends(): ApiResult<List<FriendDto>> = runCatching {
        val r: HttpResponse = client.get("api/friends")
        parseResult<List<FriendDto>>(r)
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun listPendingRequests(): ApiResult<List<FriendRequestDto>> = runCatching {
        val r: HttpResponse = client.get("api/friends/requests/pending")
        parseResult<List<FriendRequestDto>>(r)
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun sendRequest(friendKey: String): ApiResult<FriendRequestDto> = runCatching {
        val r: HttpResponse = client.post("api/friends/requests") {
            setBody(SendFriendRequestRequest(friendKey))
        }
        parseResult<FriendRequestDto>(r)
    }.getOrElse { ApiResult.Failure(it) }

    // kind: "Qr" (okutan hemen arkadaş olur) | "Link" (istek olarak düşer)
    suspend fun createCode(kind: String): ApiResult<FriendCodeDto> = runCatching {
        val r: HttpResponse = client.post("api/friends/codes") {
            setBody(CreateFriendCodeRequest(kind))
        }
        parseResult<FriendCodeDto>(r)
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun redeemCode(code: String): ApiResult<RedeemFriendCodeResponse> = runCatching {
        val r: HttpResponse = client.post("api/friends/codes/redeem") {
            setBody(RedeemFriendCodeRequest(code))
        }
        parseResult<RedeemFriendCodeResponse>(r)
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun accept(requestId: String): ApiResult<Unit> = runCatching {
        val r: HttpResponse = client.post("api/friends/requests/$requestId/accept")
        if (r.status == HttpStatusCode.NoContent || r.status.value in 200..299)
            ApiResult.Success(Unit) else ApiResult.Error(r.status.value)
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun reject(requestId: String): ApiResult<Unit> = runCatching {
        val r: HttpResponse = client.post("api/friends/requests/$requestId/reject")
        if (r.status == HttpStatusCode.NoContent || r.status.value in 200..299)
            ApiResult.Success(Unit) else ApiResult.Error(r.status.value)
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun unfriend(userId: String): ApiResult<Unit> = runCatching {
        val r: HttpResponse = client.delete("api/friends/$userId")
        if (r.status == HttpStatusCode.NoContent || r.status.value in 200..299)
            ApiResult.Success(Unit) else ApiResult.Error(r.status.value)
    }.getOrElse { ApiResult.Failure(it) }

    // ─────────── Profil fotoğrafı ───────────

    suspend fun avatars(): ApiResult<List<AvatarRef>> = runCatching {
        parseResult<List<AvatarRef>>(client.get("api/avatars"))
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun avatar(userId: String): ApiResult<AvatarDataDto> = runCatching {
        parseResult<AvatarDataDto>(client.get("api/avatars/$userId"))
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun setAvatar(sealed: AvatarDataDto): ApiResult<Unit> = runCatching {
        val r: HttpResponse = client.put("api/avatars/me") { setBody(sealed) }
        if (r.status.value in 200..299) ApiResult.Success(Unit) else ApiResult.Error(r.status.value)
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun missingAvatarKeys(): ApiResult<AvatarMissingDto> = runCatching {
        parseResult<AvatarMissingDto>(client.get("api/avatars/me/missing"))
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun shareAvatar(version: String, keys: List<AvatarKeyDto>): ApiResult<Unit> = runCatching {
        val r: HttpResponse = client.put("api/avatars/me/keys") { setBody(ShareAvatarRequest(version, keys)) }
        if (r.status.value in 200..299) ApiResult.Success(Unit) else ApiResult.Error(r.status.value)
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun dropAvatarKey(userId: String): ApiResult<Unit> = runCatching {
        val r: HttpResponse = client.delete("api/avatars/$userId/key")
        if (r.status.value in 200..299) ApiResult.Success(Unit) else ApiResult.Error(r.status.value)
    }.getOrElse { ApiResult.Failure(it) }

    suspend fun removeAvatar(): ApiResult<Unit> = runCatching {
        val r: HttpResponse = client.delete("api/avatars/me")
        if (r.status.value in 200..299) ApiResult.Success(Unit) else ApiResult.Error(r.status.value)
    }.getOrElse { ApiResult.Failure(it) }

    private suspend inline fun <reified Resp> parseResult(resp: HttpResponse): ApiResult<Resp> =
        when {
            resp.status.value in 200..299 -> ApiResult.Success(resp.body())
            else -> {
                val key = runCatching { resp.body<ApiErrorBody>().error }.getOrNull()
                ApiResult.Error(resp.status.value, key)
            }
        }

    fun close() { client.close() }
}
