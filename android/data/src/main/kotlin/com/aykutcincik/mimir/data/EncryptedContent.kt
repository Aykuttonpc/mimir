package com.aykutcincik.mimir.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/**
 * Şifreli bir mesajın `content` alanında taşınan biçimi: sabit önek + JSON.
 * Sunucu ve şifrelemeyi bilmeyen istemciler bunu düz metin gibi taşır.
 */
@Serializable
data class EncryptedContent(
    /** Gönderen cihazın Curve25519 anahtarı. */
    @SerialName("s") val sender: String,
    /** Hedef cihazın Curve25519 anahtarı; zarf yalnızca o cihazda çözülür. */
    @SerialName("r") val recipient: String,
    /** 0: oturum açan ilk mesaj, 1: olağan mesaj. */
    @SerialName("k") val kind: Int,
    @SerialName("b") val body: String,
) {
    fun encode(): String = PREFIX + json.encodeToString(serializer(), this)

    companion object {
        const val PREFIX = "mimir-e2ee:1:"
        private val json = Json { ignoreUnknownKeys = true }

        fun isEncrypted(content: String?): Boolean = content?.startsWith(PREFIX) == true

        fun decode(content: String): EncryptedContent? {
            if (!content.startsWith(PREFIX)) return null
            return runCatching {
                json.decodeFromString(serializer(), content.removePrefix(PREFIX))
            }.getOrNull()
        }
    }
}
