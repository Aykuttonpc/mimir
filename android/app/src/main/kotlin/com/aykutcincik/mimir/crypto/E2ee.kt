package com.aykutcincik.mimir.crypto

import android.content.Context
import android.util.Log
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.crypto.ffi.CryptoException
import com.aykutcincik.mimir.crypto.ffi.CryptoMachine
import com.aykutcincik.mimir.crypto.ffi.Envelope
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.CryptoDeviceDto
import com.aykutcincik.mimir.data.EncryptedContent
import com.aykutcincik.mimir.data.KeysApi
import com.aykutcincik.mimir.data.MessageDto
import com.aykutcincik.mimir.data.OneTimeKeyDto
import com.aykutcincik.mimir.data.RegisterCryptoDeviceRequest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** Şifreleme yapılamadığında mesaj düz metne düşürülmez; kullanıcıya gösterilir. */
class E2eeException(message: String) : Exception(message)

/**
 * Birebir sohbetlerin uçtan uca şifrelemesi (ADR-024). Şimdilik kullanıcı başına tek
 * etkin cihaz: son giriş yapan cihaz rehberdeki diğerlerinin yerini alır.
 */
object E2ee {
    const val UNREADABLE = "🔒 Bu mesaj bu cihazda açılamıyor"
    const val PREVIEW = "🔒 Şifreli mesaj"

    private const val TAG = "MimirE2ee"
    private const val MAX_CONTENT_LENGTH = 4000
    private const val FALLBACK_ROTATION_MS = 7L * 24 * 60 * 60 * 1000
    private const val DIRECTORY_TTL_MS = 60_000L

    private class Session(
        val userId: String,
        val store: SecureStore,
        val machine: CryptoMachine,
        val api: KeysApi,
    ) {
        val curve: String = machine.identityKeys().curve25519
    }

    private class Directory(val devices: List<CryptoDeviceDto>, val fetchedAt: Long)

    // Olm durumu sıralı ilerler; şifreleme, çözme ve diske yazma tek sırada yapılır.
    private val mutex = Mutex()
    @Volatile private var session: Session? = null
    private val directory = HashMap<String, Directory>()

    /** Durumu yükler; rehberle eşitleme yapmaz (bildirim servisi gibi kısa işler için). */
    suspend fun attach(context: Context, accessToken: String, userId: String) {
        withContext(Dispatchers.IO) { mutex.withLock { open(context, accessToken, userId) } }
    }

    /** Girişten sonra: cihazı rehbere kaydeder ve anahtar havuzunu tamamlar. */
    suspend fun sync(context: Context, accessToken: String, userId: String) = withContext(Dispatchers.IO) {
        runCatching {
            mutex.withLock {
                val s = open(context, accessToken, userId) ?: return@withLock
                publish(context, s)
            }
        }.onFailure { Log.w(TAG, "rehber eşitlenemedi", it) }
        Unit
    }

    /** Sunucu bir sohbeti sonradan "grup" gösterip düz gönderime zorlayamasın diye cihazda tutulur. */
    fun rememberDirect(context: Context, conversationId: String) {
        directPrefs(context).edit().putBoolean(conversationId, true).apply()
    }

    fun isKnownDirect(context: Context, conversationId: String): Boolean =
        directPrefs(context).getBoolean(conversationId, false)

    private fun directPrefs(context: Context) =
        context.getSharedPreferences("e2ee_direct", Context.MODE_PRIVATE)

    /** Karşı kullanıcıya şifreli gönderilebiliyor mu (rehberde cihazı var mı)? */
    suspend fun canEncryptTo(peerUserId: String): Boolean = withContext(Dispatchers.IO) {
        val s = session ?: return@withContext false
        mutex.withLock { devicesOf(s, peerUserId, refresh = true)?.isNotEmpty() == true }
    }

    /**
     * Gönderilecek `content` değerini üretir. Şifrelenemeyen mesaj için düz metin dönmez,
     * [E2eeException] atılır: rehberi sunucu tutar, cihaz listesini boş gösterebilir.
     */
    suspend fun encryptFor(peerUserId: String, plaintext: String): String = withContext(Dispatchers.IO) {
        val s = session ?: throw E2eeException("Bu cihazda şifreleme hazır değil. Mesaj gönderilmedi.")
        mutex.withLock {
            // Rehber okunamadıysa cihazı yok sayılmaz; yoksa ağ hatası mesajı düz gönderirdi.
            val devices = devicesOf(s, peerUserId, refresh = false)
                ?: throw E2eeException("Şifreleme anahtarları alınamadı. Mesaj gönderilmedi, tekrar dene.")
            // Boş liste önbellekten gelmiş olabilir; karşı taraf bu arada cihaz kaydetmiş olabilir.
            val device = devices.lastOrNull()
                ?: devicesOf(s, peerUserId, refresh = true)?.lastOrNull()
                ?: throw E2eeException("Karşı tarafın şifreleme destekli bir cihazı yok. Mesaj gönderilmedi.")
            try {
                if (!s.machine.hasSession(device.curve25519)) {
                    val claimed = (s.api.claim(peerUserId, device.deviceId) as? ApiResult.Success)?.value
                        ?.firstOrNull { it.curve25519 == device.curve25519 }
                    val key = claimed?.oneTimeKey
                        ?: throw E2eeException("Karşı cihazın anahtarı alınamadı, tekrar dene")
                    s.machine.startSession(device.curve25519, claimed.ed25519, key.key, key.signature)
                }
                val envelope = s.machine.encrypt(device.curve25519, plaintext)
                val content = EncryptedContent(
                    sender = s.curve,
                    recipient = device.curve25519,
                    kind = envelope.kind.toInt(),
                    body = envelope.body,
                ).encode()
                if (content.length > MAX_CONTENT_LENGTH) throw E2eeException("Mesaj çok uzun")
                s.store.remember(content, plaintext)
                content
            } catch (e: CryptoException) {
                throw E2eeException("Karşı cihazın anahtarı doğrulanamadı")
            } finally {
                // Durum yazılmadan gönderilirse yeniden açılışta aynı anahtar bir daha kullanılır.
                persist(s)
            }
        }
    }

    suspend fun reveal(message: MessageDto): MessageDto {
        if (!EncryptedContent.isEncrypted(message.content)) return message
        return message.copy(content = reveal(message.content, message.senderId))
    }

    /** Şifreli içeriği okunur metne çevirir; şifreli değilse aynen döner. */
    suspend fun reveal(content: String, senderId: String): String = open(content, senderId) ?: UNREADABLE

    /**
     * [reveal] gibi, ama geçici bir engelde (oturum yok, rehbere ulaşılamadı) `null` döner.
     * Böylece çağıran mesajı "açılamıyor" diye kalıcı kaydetmek yerine sonra yeniden dener.
     */
    suspend fun open(content: String, senderId: String): String? {
        if (!EncryptedContent.isEncrypted(content)) return content
        val s = session ?: return null
        return withContext(Dispatchers.IO) {
            mutex.withLock {
                s.store.plaintextOf(content)?.let { return@withLock it }
                val wire = EncryptedContent.decode(content) ?: return@withLock UNREADABLE
                if (senderId == s.userId || wire.recipient != s.curve) return@withLock UNREADABLE
                // Gönderen anahtar gerçekten o kullanıcının rehberdeki cihazı olmalı.
                var known = devicesOf(s, senderId, refresh = false)?.any { it.curve25519 == wire.sender } == true
                if (!known) {
                    when (val r = s.api.userDevices(senderId)) {
                        is ApiResult.Success -> {
                            directory[senderId] = Directory(r.value, System.currentTimeMillis())
                            known = r.value.any { it.curve25519 == wire.sender }
                        }
                        is ApiResult.Failure -> return@withLock null
                        is ApiResult.Error -> Unit
                    }
                }
                if (!known) return@withLock UNREADABLE
                try {
                    val plaintext = s.machine.decrypt(wire.sender, Envelope(wire.kind.toUByte(), wire.body))
                    s.store.remember(content, plaintext)
                    persist(s)
                    plaintext
                } catch (e: CryptoException) {
                    Log.w(TAG, "mesaj çözülemedi: ${e.message}")
                    UNREADABLE
                }
            }
        }
    }

    /** Bu kullanıcının açık deposu; şifreleme başlatılamadıysa `null`. */
    internal fun storeOf(userId: String): SecureStore? = session?.takeIf { it.userId == userId }?.store

    /** Sohbet listesi önizlemesi: yalnızca daha önce çözülmüş metni gösterir, oturumu ilerletmez. */
    suspend fun preview(content: String?): String? {
        if (!EncryptedContent.isEncrypted(content)) return content
        val s = session ?: return PREVIEW
        return withContext(Dispatchers.IO) { s.store.plaintextOf(content!!) ?: PREVIEW }
    }

    /** Henüz çözülmemiş şifreli mesaj mı? Eski sayfaların da çekilmesi gerekip gerekmediğini söyler. */
    suspend fun isPending(message: MessageDto): Boolean {
        if (!EncryptedContent.isEncrypted(message.content)) return false
        val s = session ?: return false
        return withContext(Dispatchers.IO) { s.store.plaintextOf(message.content) == null }
    }

    private fun open(context: Context, accessToken: String, userId: String): Session? {
        session?.let { if (it.userId == userId) return rebind(it, accessToken) }
        return try {
            val store = SecureStore(context.applicationContext, userId)
            val machine = store.readState()
                ?.let { runCatching { CryptoMachine.restore(it, store.pickleKey) }.getOrNull() }
                ?: CryptoMachine.create().also { store.writeState(it.exportState(store.pickleKey)) }
            directory.clear()
            Session(userId, store, machine, Apis.keys(accessToken)).also { session = it }
        } catch (e: Throwable) {
            // Yerel kitaplık ya da Keystore kullanılamıyorsa uygulama şifrelemesiz çalışmayı sürdürür.
            Log.e(TAG, "şifreleme başlatılamadı", e)
            null
        }
    }

    private fun rebind(current: Session, accessToken: String): Session {
        current.api.close()
        return Session(current.userId, current.store, current.machine, Apis.keys(accessToken)).also { session = it }
    }

    private suspend fun publish(context: Context, s: Session) {
        val keys = s.machine.identityKeys()
        val registered = s.api.registerDevice(
            RegisterCryptoDeviceRequest(
                curve25519 = keys.curve25519,
                ed25519 = keys.ed25519,
                label = deviceLabel(context),
                signature = s.machine.sign("mimir-device:${s.userId}:${keys.curve25519}"),
            ),
        )
        val me = (registered as? ApiResult.Success)?.value ?: return

        (s.api.myDevices() as? ApiResult.Success)?.value
            ?.filter { it.curve25519 != keys.curve25519 }
            ?.forEach { s.api.removeDevice(it.deviceId) }

        val prefs = context.getSharedPreferences("e2ee", Context.MODE_PRIVATE)
        val rotatedKey = "fallback_rotated_${s.userId}"
        val rotationDue = System.currentTimeMillis() - prefs.getLong(rotatedKey, 0) > FALLBACK_ROTATION_MS
        if ((!me.hasFallbackKey || rotationDue) && s.machine.unpublishedFallbackKey() == null) {
            s.machine.generateFallbackKey()
        }
        // Havuzun yarısı, karşı tarafın alıp henüz kullanmadığı anahtarlara bırakılır.
        val target = s.machine.maxOneTimeKeys().toInt() / 2
        if (me.oneTimeKeyCount < target / 2) {
            s.machine.generateOneTimeKeys((target - me.oneTimeKeyCount).toUInt())
        }
        // Yüklenen anahtarın özel yarısı diskte olmalı; yoksa onunla açılan oturum çözülemez.
        persist(s)

        val fallback = s.machine.unpublishedFallbackKey()
        val oneTime = s.machine.unpublishedOneTimeKeys()
        var uploaded = true
        if (fallback != null) {
            uploaded = s.api.setFallbackKey(me.deviceId, OneTimeKeyDto(fallback.keyId, fallback.key, fallback.signature)) is ApiResult.Success
        }
        if (uploaded && oneTime.isNotEmpty()) {
            uploaded = s.api.uploadOneTimeKeys(
                me.deviceId, oneTime.map { OneTimeKeyDto(it.keyId, it.key, it.signature) },
            ) is ApiResult.Success
        }
        if (uploaded && (fallback != null || oneTime.isNotEmpty())) {
            s.machine.markKeysAsPublished()
            persist(s)
            if (fallback != null) prefs.edit().putLong(rotatedKey, System.currentTimeMillis()).apply()
        }
    }

    /** Rehberdeki ad cihazı tanıtmaz: marka ve model yerine kuruluma özgü rastgele bir ad. */
    private fun deviceLabel(context: Context): String {
        val prefs = context.getSharedPreferences("e2ee", Context.MODE_PRIVATE)
        prefs.getString("device_label", null)?.let { return it }
        val label = "cihaz-" + (1..6).map { "abcdefghjkmnpqrstuvwxyz23456789".random() }.joinToString("")
        prefs.edit().putString("device_label", label).apply()
        return label
    }

    private suspend fun devicesOf(s: Session, userId: String, refresh: Boolean): List<CryptoDeviceDto>? {
        val cached = directory[userId]
        val now = System.currentTimeMillis()
        if (cached != null && !refresh && now - cached.fetchedAt < DIRECTORY_TTL_MS) return cached.devices
        val fetched = (s.api.userDevices(userId) as? ApiResult.Success)?.value
            ?: return cached?.devices
        directory[userId] = Directory(fetched, now)
        return fetched
    }

    private fun persist(s: Session) {
        s.store.writeState(s.machine.exportState(s.store.pickleKey))
    }
}
