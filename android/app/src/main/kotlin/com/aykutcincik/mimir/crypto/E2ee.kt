package com.aykutcincik.mimir.crypto

import android.content.Context
import android.util.Log
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.crypto.ffi.ApprovedBy
import com.aykutcincik.mimir.crypto.ffi.ClaimedKey
import com.aykutcincik.mimir.crypto.ffi.CryptoException
import com.aykutcincik.mimir.crypto.ffi.CryptoMachine
import com.aykutcincik.mimir.crypto.ffi.DirectoryDevice
import com.aykutcincik.mimir.crypto.ffi.FlowException
import com.aykutcincik.mimir.crypto.ffi.GroupEngine
import com.aykutcincik.mimir.crypto.ffi.GroupException
import com.aykutcincik.mimir.crypto.ffi.GroupMachine
import com.aykutcincik.mimir.crypto.ffi.Item
import com.aykutcincik.mimir.crypto.ffi.ItemKind
import com.aykutcincik.mimir.crypto.ffi.OpenedItem
import com.aykutcincik.mimir.crypto.ffi.PeerTrust
import com.aykutcincik.mimir.crypto.ffi.isSealed
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.CryptoDeviceDto
import com.aykutcincik.mimir.data.DeviceApprovalDto
import com.aykutcincik.mimir.data.KeysApi
import com.aykutcincik.mimir.data.OneTimeKeyDto
import com.aykutcincik.mimir.data.RegisterCryptoDeviceRequest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** Şifreleme yapılamadığında mesaj düz metne düşürülmez; kullanıcıya gösterilir. */
open class E2eeException(message: String) : Exception(message)

/** Karşı tarafın cihazı kullanıcı onayı bekliyor. */
class NeedsApprovalException(
    message: String = "Güvenlik kodu değişti. Devam etmek için kişinin cihazlarını onayla.",
) : E2eeException(message)

/** Geçici engel: sunucuya ulaşılamadı. İş sonra yeniden denenir. */
class E2eeNetworkException(
    message: String = "Şifreleme anahtarları alınamadı. Bağlantını kontrol edip tekrar dene.",
) : E2eeException(message)

/** Uçtan uca şifreleme oturumu (ADR-024). Cihaz güveni ve zarf kuralları `crypto/` çekirdeğindedir. */
object E2ee {
    const val UNREADABLE = "🔒 Bu mesaj bu cihazda açılamıyor"
    const val PREVIEW = "🔒 Şifreli mesaj"

    /** Mühürlü fotoğraf anahtarının sohbet yerine taşıdığı ad. */
    internal const val AVATAR_CONTEXT = "avatar"

    private const val TAG = "MimirE2ee"
    private const val PREFS = "e2ee"
    private const val FALLBACK_ROTATION_MS = 7L * 24 * 60 * 60 * 1000
    private const val DIRECTORY_TTL_MS = 60_000L

    private class Session(
        val userId: String,
        val accessToken: String,
        val store: SecureStore,
        val machine: CryptoMachine,
        val groups: GroupMachine,
    ) {
        val api: KeysApi = Apis.keys(accessToken)
        private val link = GroupLink(userId, store, accessToken) { id, force -> refreshForGroup(id, force) }
        val engine = GroupEngine(machine, groups, store.pickleKey, link)

        fun closeApis() {
            api.close()
            link.close()
        }
    }

    /** Güvenlik ekranı satırı. */
    data class Device(
        val deviceId: String,
        val curve25519: String,
        val label: String,
        val trusted: Boolean,
        val thisDevice: Boolean,
        /** Kendi öbür cihazımla ortak kod; iki ekranda aynıysa araya giren yoktur. */
        val code: String? = null,
    )

    data class Security(val trust: PeerTrust, val safetyNumber: String?, val devices: List<Device>)

    // Olm durumu sıralı ilerler; şifreleme, çözme ve diske yazma tek sırada yapılır.
    private val mutex = Mutex()
    @Volatile private var session: Session? = null
    private val directoryAge = HashMap<String, Long>()

    private val _broken = MutableStateFlow(false)
    /** Kayıtlı kimlik açılamıyor; kullanıcı sıfırlayana kadar şifreleme kapalıdır. */
    val broken: StateFlow<Boolean> = _broken

    private val _unapproved = MutableStateFlow(false)
    /** Kendi hesabımıza eklenmiş, onaylanmamış başka bir cihaz var. */
    val ownDeviceWaiting: StateFlow<Boolean> = _unapproved

    /** Girişten sonra: cihazı rehbere kaydeder ve anahtar havuzunu tamamlar. */
    suspend fun sync(context: Context, accessToken: String, userId: String): Boolean =
        attach(context, accessToken, userId, publish = true)

    /** Oturumu açar; cihaz daha önce kaydedildiyse rehbere gitmez (bildirim gibi kısa işler için). */
    suspend fun attach(context: Context, accessToken: String, userId: String, publish: Boolean = false): Boolean =
        withContext(Dispatchers.IO) {
            mutex.withLock {
                val s = open(context, accessToken, userId) ?: return@withLock false
                if (publish || Apis.deviceId == null) {
                    try {
                        publish(context, s)
                    } catch (e: E2eeException) {
                        Log.w(TAG, "rehber eşitlenemedi: ${e.message}")
                    }
                }
                Apis.deviceId != null
            }
        }

    /** Bu cihazdaki kimliği ve mesajları siler, yenisini kurar. Yalnızca kullanıcı isteyince çağrılır. */
    suspend fun reset(context: Context, accessToken: String, userId: String): Boolean {
        erase(context, userId)
        return sync(context, accessToken, userId)
    }

    /** [reset]'in yalnızca silen yarısı; kaldırılan cihazın oturumu kalmadığı için yenisi kurulamaz. */
    suspend fun erase(context: Context, userId: String) = withContext(Dispatchers.IO) {
        mutex.withLock {
            session?.let { it.closeApis(); it.store.close() }
            session = null
            Apis.deviceId = null
            prefs(context).edit().remove(deviceIdKey(userId)).remove(rotatedKey(userId)).commit()
            SecureStore.wipe(context.applicationContext, userId)
            _broken.value = false
            _unapproved.value = false
        }
    }

    /** Çıkışta: sonraki kullanıcı bu oturumla iş yapmasın. */
    suspend fun close() = withContext(Dispatchers.IO) {
        mutex.withLock {
            session?.let { it.closeApis(); it.store.close() }
            session = null
            Apis.deviceId = null
            _unapproved.value = false
        }
    }

    // ───────────── Sohbetler ─────────────

    /** Sunucu bir sohbeti sonradan "grup" gösterip düz gönderime zorlayamasın diye çekirdekte tutulur. */
    suspend fun rememberDirect(conversationId: String, peerUserId: String) = locked { s ->
        guard { s.machine.rememberDirect(conversationId, peerUserId) }
        persist(s)
    }

    suspend fun isKnownDirect(conversationId: String): Boolean = locked { it.machine.isDirect(conversationId) }

    /** Karşı kullanıcıya şifreli gönderilebiliyor mu? */
    suspend fun trustOf(peerUserId: String): PeerTrust = locked { refreshDirectory(it, peerUserId, force = false) }

    /**
     * Gönderilecek zarfı üretir. Şifrelenemeyen içerik için düz metin dönmez,
     * [E2eeException] atılır: cihaz listesini sunucu tutar, boş gösterebilir.
     */
    suspend fun seal(
        peerUserId: String,
        kind: ItemKind,
        conversationId: String,
        id: String,
        body: String,
        sentAtMs: Long,
        onlyDevice: String? = null,
    ): String = locked { s ->
        refreshDirectory(s, s.userId, force = false)
        when (refreshDirectory(s, peerUserId, force = false)) {
            PeerTrust.NO_DEVICES ->
                throw E2eeException("Karşı tarafın şifreleme destekli bir cihazı yok. Gönderilmedi.")
            PeerTrust.IDENTITY_CHANGED -> throw NeedsApprovalException()
            PeerTrust.TRUSTED, PeerTrust.NEW_DEVICE -> Unit
        }
        openMissing(s, peerUserId)
        openMissing(s, s.userId)
        val item = Item(kind, conversationId, id, body, sentAtMs)
        guard { s.machine.seal(peerUserId, item, onlyDevice) }.also {
            // Durum yazılmadan gönderilirse yeniden açılışta aynı anahtar bir daha kullanılır.
            persist(s)
        }
    }

    /**
     * Gelen zarfı çözer ve sonucu, şifreleme durumu diske yazılmadan önce [save] ile kaydettirir;
     * arada kapanırsa zarf yeniden çözülebilir. Kalıcı olarak açılamıyorsa [save] `null` alır.
     */
    internal suspend fun receive(
        senderId: String,
        conversationId: String?,
        id: String?,
        content: String,
        save: (OpenedItem?) -> Unit,
    ) = locked { s ->
        val item = try {
            openWithRefresh(s, senderId, conversationId, id, content)
        } catch (e: CryptoException.UntrustedDevice) {
            throw NeedsApprovalException()
        } catch (e: CryptoException) {
            Log.w(TAG, "zarf açılamadı: ${e.javaClass.simpleName}")
            null
        }
        save(item)
        persist(s)
    }

    /** [receive]'in grup zarfı için olanı. Grup durumu, mesajlar kaydedildikten sonra topluca yazılır. */
    internal suspend fun receiveGroup(
        senderId: String,
        conversationId: String,
        id: String,
        content: String,
        save: (OpenedItem?) -> Unit,
    ) = locked { s ->
        val item = translated {
            try {
                s.engine.open(senderId, conversationId, id, content)
            } catch (e: FlowException.Group) {
                Log.w(TAG, "grup zarfı açılamadı: ${e.kind.javaClass.simpleName}")
                null
            }
        }
        save(item)
    }

    /** Şifreli grupta aramaya yalnızca grubun doğrulanmış üyeleri bağlanır; listeyi sunucu belirleyemez. */
    suspend fun mayCall(conversationId: String, userId: String): Boolean =
        locked { it.engine.mayCall(conversationId, userId) }

    /** Arama sinyali: kaydedilmez, yalnızca çözülür. Açılamazsa `null`. */
    suspend fun openCall(senderId: String, content: String): OpenedItem? {
        if (!isSealed(content)) return null
        var opened: OpenedItem? = null
        receive(senderId, null, null, content) { opened = it }
        return opened
    }

    // ───────────── Gruplar ─────────────

    /** Grup bu cihazda şifreli diye sabitlendi mi? Sunucu bunu geri alamaz. */
    fun isGroupEncrypted(conversationId: String): Boolean =
        session?.engine?.isEncrypted(conversationId) == true

    /** Ortak grup akışını çalıştırır. Mesaj indirebilen işler [MessageBox.withGroups] ile çağrılır. */
    internal suspend fun <T> withEngine(block: (GroupEngine) -> T): T = locked { s -> translated { block(s.engine) } }

    /**
     * Profil fotoğrafının anahtarını, güvenilen cihazların her birine ayrı mühürler (ADR-032).
     * @return cihazın curve25519 anahtarından zarfa
     */
    internal suspend fun sealAvatar(userId: String, curves: List<String>, version: String, note: String): Map<String, String> =
        locked { s ->
            val trust = refreshDirectory(s, userId, force = false)
            if (userId != s.userId && (trust == PeerTrust.NO_DEVICES || trust == PeerTrust.IDENTITY_CHANGED)) return@locked emptyMap()
            val ready = s.machine.devicesOf(userId).filter { it.trusted && it.active && it.curve25519 in curves }
            if (ready.isEmpty()) return@locked emptyMap()
            openMissing(s, userId)
            val item = Item(ItemKind.AVATAR, AVATAR_CONTEXT, version, note, System.currentTimeMillis())
            ready.mapNotNull { d ->
                try {
                    d.curve25519 to s.machine.seal(userId, item, d.curve25519)
                } catch (e: CryptoException) {
                    null
                }
            }.toMap().also { persist(s) }
        }

    /** Bu kullanıcının açık deposu; şifreleme başlatılamadıysa `null`. */
    internal fun storeOf(userId: String): SecureStore? = session?.takeIf { it.userId == userId }?.store

    /** Cihazda kaydı olmayan sohbetin liste önizlemesi. */
    fun preview(content: String?): String? = if (content != null && isSealed(content)) PREVIEW else content

    // ───────────── Cihazlar ve güven ─────────────

    suspend fun security(userId: String): Security = locked { s ->
        val listed = fetchDevices(s, userId)
        val trust = applyDirectory(s, userId, listed)
        val mine = userId == s.userId
        // Kod iki tarafın bütün cihazlarını kapsar; kendi listemiz de güncel olmalı.
        if (!mine) refreshDirectory(s, s.userId, force = true)
        val known = s.machine.devicesOf(userId).filter { it.active }.associateBy { it.curve25519 }
        val own = s.machine.identityKeys().curve25519
        Security(
            trust = trust,
            safetyNumber = if (mine) null else s.machine.safetyNumber(userId),
            devices = listed.mapNotNull { d ->
                val thisDevice = d.curve25519 == own
                val entry = known[d.curve25519]
                if (entry == null && !thisDevice) return@mapNotNull null
                Device(
                    d.deviceId, d.curve25519, d.label.orEmpty(), thisDevice || entry?.trusted == true, thisDevice,
                    code = if (mine && !thisDevice) s.machine.ownDeviceCode(d.curve25519) else null,
                )
            },
        )
    }

    /** Kullanıcının ekranda gördüğü cihazlara güvenir; o sırada eklenen başka biri kapsanmaz. */
    suspend fun trustDevices(userId: String, curves: List<String>) = locked { s ->
        curves.forEach { guard { s.machine.trustDevice(userId, it) } }
        s.engine.recheck()
        persist(s)
    }

    suspend fun approveOwnDevice(device: Device) {
        locked { s ->
            val signature = guard { s.machine.approveOwnDevice(device.curve25519) }
            persist(s)
            noteOwnDevices(s)
            val approval = DeviceApprovalDto(s.machine.identityKeys().ed25519, signature)
            if (s.api.approveDevice(device.deviceId, approval) !is ApiResult.Success) throw E2eeNetworkException()
        }
        updateGroups()
    }

    suspend fun removeOwnDevice(device: Device) {
        locked { s ->
            if (s.api.removeDevice(device.deviceId) !is ApiResult.Success) throw E2eeNetworkException()
            refreshDirectory(s, s.userId, force = true)
        }
        updateGroups()
    }

    /** Hesabın cihazları değişti: onay bekleyen var mı, yeniden bakılır. */
    suspend fun refreshOwnDevices() = locked { s ->
        refreshDirectory(s, s.userId, force = true)
        s.engine.recheck()
    }

    /** Onaylanan cihaz gruplara girer, kaldırılan çıkar ve anahtar yenilenir. */
    private suspend fun updateGroups() {
        try {
            MessageBox.withGroups { it.addOwnDevices() }
        } catch (e: E2eeException) {
            // Karar geçerli; gruplara sıradaki mesajdan önce işlenir.
            Log.w(TAG, "cihaz değişikliği gruplara işlenemedi: ${e.message}")
        }
    }

    // ───────────── İç işler ─────────────

    private suspend fun <T> locked(block: suspend (Session) -> T): T = withContext(Dispatchers.IO) {
        suspend fun step(): T = block(session ?: throw E2eeException("Bu cihazda şifreleme hazır değil."))
        if (currentCoroutineContext()[Held] != null) step() else mutex.withLock { step() }
    }

    private inline fun <T> translated(block: () -> T): T = try {
        block()
    } catch (e: FlowException) {
        throw e.toE2ee()
    }

    private inline fun <T> guard(block: () -> T): T = try {
        block()
    } catch (e: CryptoException.UntrustedDevice) {
        throw NeedsApprovalException()
    } catch (e: CryptoException) {
        Log.w(TAG, "çekirdek reddetti: ${e.javaClass.simpleName}")
        throw E2eeException("Karşı cihazın anahtarı doğrulanamadı.")
    }

    private fun open(context: Context, accessToken: String, userId: String): Session? {
        session?.let {
            if (it.userId == userId && it.accessToken == accessToken) return it
            it.closeApis()
            if (it.userId == userId) {
                return Session(userId, accessToken, it.store, it.machine, it.groups).also { s -> session = s }
            }
            it.store.close()
            session = null
            Apis.deviceId = null
        }
        return try {
            val store = SecureStore(context.applicationContext, userId)
            val saved = store.readState()
            // Kimliksiz kalan grup anahtarları yeni kimlikle açılamaz.
            if (saved == null) store.groups.clear()
            val machine = if (saved == null) {
                CryptoMachine.create(userId).also { store.writeState(it.exportState(store.pickleKey)) }
            } else {
                try {
                    CryptoMachine.restore(saved, store.pickleKey)
                } catch (e: CryptoException) {
                    throw BrokenStoreException(e)
                }
            }
            val groups = try {
                GroupMachine.restore(machine, store.groups.parts(), store.pickleKey)
            } catch (e: GroupException) {
                throw BrokenStoreException(e)
            }
            directoryAge.clear()
            _broken.value = false
            Apis.deviceId = prefs(context).getString(deviceIdKey(userId), null)
            Session(userId, accessToken, store, machine, groups).also { session = it }
        } catch (e: BrokenStoreException) {
            Log.e(TAG, "kayıtlı kimlik açılamadı", e)
            _broken.value = true
            null
        } catch (e: Throwable) {
            Log.e(TAG, "şifreleme başlatılamadı", e)
            null
        }
    }

    private suspend fun publish(context: Context, s: Session) {
        val keys = s.machine.identityKeys()
        val reply = s.api.registerDevice(
            RegisterCryptoDeviceRequest(
                curve25519 = keys.curve25519,
                ed25519 = keys.ed25519,
                label = deviceLabel(context),
                signature = s.machine.registrationSignature(),
            ),
        )
        if (reply is ApiResult.Error) DeviceRemoval.note(context, s.userId, reply)
        val me = reply.orNetworkError()
        Apis.deviceId = me.deviceId
        prefs(context).edit().putString(deviceIdKey(s.userId), me.deviceId).apply()

        val lastRotation = prefs(context).getLong(rotatedKey(s.userId), 0)
        val rotationDue = System.currentTimeMillis() - lastRotation > FALLBACK_ROTATION_MS
        if ((!me.hasFallbackKey || rotationDue) && s.machine.unpublishedFallbackKey() == null) {
            s.machine.generateFallbackKey()
        }
        // Havuzun yarısı, karşı tarafın alıp henüz kullanmadığı anahtarlara bırakılır.
        val target = s.machine.maxOneTimeKeys().toInt() / 2
        if (me.oneTimeKeyCount < target / 2 && s.machine.unpublishedOneTimeKeys().isEmpty()) {
            s.machine.generateOneTimeKeys((target - me.oneTimeKeyCount).toUInt())
        }
        // Yüklenen anahtarın özel yarısı diskte olmalı; yoksa onunla açılan oturum çözülemez.
        persist(s)

        val fallback = s.machine.unpublishedFallbackKey()
        val oneTime = s.machine.unpublishedOneTimeKeys()
        if (fallback != null) {
            s.api.setFallbackKey(me.deviceId, OneTimeKeyDto(fallback.keyId, fallback.key, fallback.signature))
                .orNetworkError()
        }
        if (oneTime.isNotEmpty()) {
            s.api.uploadOneTimeKeys(me.deviceId, oneTime.map { OneTimeKeyDto(it.keyId, it.key, it.signature) })
                .orNetworkError()
        }
        if (fallback != null || oneTime.isNotEmpty()) {
            s.machine.markKeysAsPublished()
            persist(s)
            if (fallback != null) {
                prefs(context).edit().putLong(rotatedKey(s.userId), System.currentTimeMillis()).apply()
            }
        }
        refreshDirectory(s, s.userId, force = true)
        translated { s.engine.publishKeyPackages() }
    }

    private suspend fun openWithRefresh(
        s: Session, senderId: String, conversationId: String?, id: String?, content: String,
    ): OpenedItem = try {
        s.machine.open(senderId, conversationId, id, content)
    } catch (e: CryptoException.UnknownDevice) {
        // Rehberimiz eski olabilir: karşı taraf yeni cihaz eklemiştir.
        val listed = s.api.userDevices(senderId)
        // Arkadaşlık ya da ortak sohbet bitmiş: mesaj kuyrukta bekler, ötekileri durdurmaz.
        if (listed is ApiResult.Error && listed.code == 404) throw NeedsApprovalException()
        applyDirectory(s, senderId, listed.orNetworkError())
        s.machine.open(senderId, conversationId, id, content)
    } catch (e: CryptoException.UntrustedDevice) {
        refreshDirectory(s, senderId, force = false)
        s.machine.open(senderId, conversationId, id, content)
    }

    private suspend fun openMissing(s: Session, userId: String) {
        val missing = s.machine.missingSessions(userId).toSet()
        if (missing.isEmpty()) return
        for (device in fetchDevices(s, userId).filter { it.curve25519 in missing }) {
            for (claimed in s.api.claim(userId, device.deviceId).orNetworkError()) {
                val key = claimed.oneTimeKey ?: continue
                guard { s.machine.openSession(userId, ClaimedKey(claimed.curve25519, key.key, key.signature)) }
            }
        }
        persist(s)
    }

    private suspend fun fetchDevices(s: Session, userId: String): List<CryptoDeviceDto> =
        s.api.userDevices(userId).orNetworkError()

    private suspend fun refreshDirectory(s: Session, userId: String, force: Boolean): PeerTrust {
        val age = System.currentTimeMillis() - (directoryAge[userId] ?: 0)
        if (!force && age in 0 until DIRECTORY_TTL_MS) return s.machine.trust(userId)
        return applyDirectory(s, userId, fetchDevices(s, userId))
    }

    private suspend fun refreshForGroup(userId: String, force: Boolean) {
        val s = session ?: throw FlowException.Network()
        val age = System.currentTimeMillis() - (directoryAge[userId] ?: 0)
        if (!force && age in 0 until DIRECTORY_TTL_MS) return
        applyDirectory(s, userId, s.api.userDevices(userId).orFlow())
    }

    private fun applyDirectory(s: Session, userId: String, listed: List<CryptoDeviceDto>): PeerTrust {
        val trust = s.machine.updateDirectory(
            userId,
            listed.map { d ->
                DirectoryDevice(
                    d.curve25519, d.ed25519, d.signature,
                    d.approvedBy?.let { ApprovedBy(it.ed25519, it.signature) },
                )
            },
        )
        persist(s)
        directoryAge[userId] = System.currentTimeMillis()
        if (userId == s.userId) noteOwnDevices(s)
        return trust
    }

    private fun noteOwnDevices(s: Session) {
        val own = s.machine.identityKeys().curve25519
        _unapproved.value = s.machine.devicesOf(s.userId).any { it.active && !it.trusted && it.curve25519 != own }
    }

    private fun persist(s: Session) = s.store.writeState(s.machine.exportState(s.store.pickleKey))

    private fun <T> ApiResult<T>.orNetworkError(): T =
        (this as? ApiResult.Success<T>)?.value ?: throw E2eeNetworkException()

    /** Rehberdeki ad cihazı tanıtmaz: marka ve model yerine kuruluma özgü rastgele bir ad. */
    private fun deviceLabel(context: Context): String {
        prefs(context).getString("device_label", null)?.let { return it }
        val label = "cihaz-" + (1..6).map { "abcdefghjkmnpqrstuvwxyz23456789".random() }.joinToString("")
        prefs(context).edit().putString("device_label", label).apply()
        return label
    }

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    private fun deviceIdKey(userId: String) = "device_id_$userId"
    private fun rotatedKey(userId: String) = "fallback_rotated_$userId"
}
