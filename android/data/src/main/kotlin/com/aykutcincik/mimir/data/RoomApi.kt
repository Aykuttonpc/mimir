package com.aykutcincik.mimir.data

import io.ktor.client.HttpClient
import io.ktor.client.engine.okhttp.OkHttp
import io.ktor.client.plugins.HttpResponseValidator
import io.ktor.client.plugins.defaultRequest
import io.ktor.client.request.header
import io.ktor.client.request.request
import io.ktor.client.request.setBody
import io.ktor.client.statement.HttpResponse
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpMethod
import io.ktor.http.contentType
import io.ktor.http.isSuccess
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive

/** Yanıtı olduğu gibi veren istemci: Pomodoro odası, grup araması ve grup şifrelemesi. */
class RoomApi(
    private val accessToken: String,
    baseUrl: String = MimirApi.DEFAULT_BASE_URL,
    private val appVersion: String = "0.0.0",
    private val appPlatform: String = "android",
    private val onVersionGate: () -> Unit = {},
    private val deviceId: () -> String? = { null },
) {
    private val client: HttpClient = HttpClient(OkHttp) {
        expectSuccess = false
        defaultRequest {
            url(baseUrl.trimEnd('/') + "/")
            header(HttpHeaders.Authorization, "Bearer $accessToken")
            header("X-App-Version", appVersion)
            header("X-App-Platform", appPlatform)
            deviceId()?.let { header("X-Device-Id", it) }
        }
        HttpResponseValidator {
            validateResponse { response ->
                if (response.status.value == 426) onVersionGate()
            }
        }
    }.withTokenRenewal()

    /** Gövdesiz yanıt "null" olarak döner. */
    suspend fun send(method: String, path: String, body: String? = null): ApiResult<String> = runCatching {
        val resp: HttpResponse = client.request(path) {
            this.method = HttpMethod.parse(method)
            if (body != null) {
                contentType(ContentType.Application.Json)
                setBody(body)
            }
        }
        val text = resp.bodyAsText()
        if (resp.status.isSuccess()) {
            ApiResult.Success(text.ifBlank { "null" })
        } else {
            val error = runCatching { Json.parseToJsonElement(text) as? JsonObject }.getOrNull()
            fun field(name: String) = runCatching { error?.get(name)?.jsonPrimitive?.contentOrNull }.getOrNull()
            ApiResult.Error(resp.status.value, field("error"), field("message"))
        }
    }.getOrElse { ApiResult.Failure(it) }

    fun close() { client.close() }
}
