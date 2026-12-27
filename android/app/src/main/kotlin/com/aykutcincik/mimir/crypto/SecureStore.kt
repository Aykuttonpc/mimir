package com.aykutcincik.mimir.crypto

import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import com.aykutcincik.mimir.data.MessageDto
import java.io.File
import java.io.FileOutputStream
import java.security.KeyStore
import java.security.SecureRandom
import java.time.Instant
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/** Kayıtlı kimlik var ama açılamıyor. Sessizce yenisi üretilmez; karar kullanıcınındır. */
internal class BrokenStoreException(cause: Throwable? = null) : Exception("şifreleme deposu açılamadı", cause)

/**
 * Bir kullanıcının bu cihazdaki şifreleme verisi: cihaz durumu ve çözülmüş mesajlar.
 * Her şey, Android Keystore'daki anahtarla sarılmış rastgele anahtarlarla şifrelidir.
 */
internal class SecureStore(context: Context, userId: String) {
    private val dir = directory(context, userId).apply { mkdirs() }
    private val keyFile = File(dir, KEY_FILE)
    private val stateFile = File(dir, STATE_FILE)

    /** Bu cihazdaki mesaj geçmişi; gövdeler aynı anahtarla şifreli durur. */
    val messages = MessageDb(context.applicationContext, databaseName(userId))

    /** Şifreli grupların anahtar durumu. */
    val groups = GroupStore(context.applicationContext, groupsName(userId))

    val photos = PhotoFiles(File(dir, PHOTO_DIR), this)

    /** vodozemac durumunu şifreleyen anahtar. */
    val pickleKey: ByteArray
    private val bodyKey: SecretKey

    init {
        val keys = loadKeys() ?: createKeys()
        pickleKey = keys.copyOfRange(0, 32)
        bodyKey = SecretKeySpec(keys, 32, 32, "AES")
    }

    fun readState(): String? = if (stateFile.exists()) stateFile.readText() else null

    fun writeState(state: String) = replace(stateFile, state.toByteArray(Charsets.UTF_8))

    fun sealText(text: String): ByteArray = seal(bodyKey, text.toByteArray(Charsets.UTF_8))

    fun openText(sealed: ByteArray): String? =
        runCatching { String(open(bodyKey, sealed), Charsets.UTF_8) }.getOrNull()

    fun sealBytes(data: ByteArray): ByteArray = seal(bodyKey, data)

    fun openBytes(sealed: ByteArray): ByteArray? = runCatching { open(bodyKey, sealed) }.getOrNull()

    fun close() {
        messages.close()
        groups.close()
    }

    private fun createKeys(): ByteArray {
        if (stateFile.exists()) throw BrokenStoreException()
        messages.clear()
        groups.clear()
        File(dir, PHOTO_DIR).deleteRecursively()
        val keys = ByteArray(64).also { SecureRandom().nextBytes(it) }
        replace(keyFile, seal(wrappingKey(), keys))
        return keys
    }

    private fun loadKeys(): ByteArray? {
        if (!keyFile.exists()) return null
        val keys = runCatching { open(wrappingKey(), keyFile.readBytes()) }
            .getOrElse { throw BrokenStoreException(it) }
        return keys.takeIf { it.size == 64 } ?: throw BrokenStoreException()
    }

    // Yarım yazılmış dosya kimliği bozar; önce yanına yazılıp yeri değiştirilir.
    private fun replace(target: File, data: ByteArray) {
        val tmp = File(dir, "${target.name}.tmp")
        FileOutputStream(tmp).use { it.write(data); it.fd.sync() }
        check(tmp.renameTo(target)) { "${target.name} yazılamadı" }
    }

    companion object {
        private const val KEY_FILE = "keys.bin"
        private const val STATE_FILE = "state.json"
        private const val PHOTO_DIR = "photos"
        private const val KEY_ALIAS = "mimir_e2ee_wrap"
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
        private const val IV_SIZE = 12

        private fun directory(context: Context, userId: String) = File(context.filesDir, "e2ee/$userId")
        private fun databaseName(userId: String) = "messages-$userId.db"
        private fun groupsName(userId: String) = "groups-$userId.db"

        /** Kullanıcının açık isteğiyle bu cihazdaki kimliği ve mesajları siler. */
        fun wipe(context: Context, userId: String) {
            directory(context, userId).deleteRecursively()
            context.deleteDatabase(databaseName(userId))
            context.deleteDatabase(groupsName(userId))
        }

        private fun wrappingKey(): SecretKey {
            val keyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
            (keyStore.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }
            val spec = KeyGenParameterSpec.Builder(
                KEY_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
            return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
                .apply { init(spec) }
                .generateKey()
        }

        private fun seal(key: SecretKey, data: ByteArray): ByteArray {
            val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, key) }
            return cipher.iv + cipher.doFinal(data)
        }

        private fun open(key: SecretKey, sealed: ByteArray): ByteArray {
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed, 0, IV_SIZE))
            return cipher.doFinal(sealed, IV_SIZE, sealed.size - IV_SIZE)
        }
    }
}

/** `written`: gönderenin yazdığı an (ms). Açılamamış mesajda 0'dır. */
internal class StoredMessage(val message: MessageDto, val unread: Boolean, val written: Long) {
    val readable: Boolean get() = written > 0
}

/** Cihazdaki mesaj deposu. Kimlikler ve zamanlar açık, mesaj gövdesi şifrelidir. */
internal class MessageDb(context: Context, name: String) : SQLiteOpenHelper(context, name, null, 2) {
    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            "CREATE TABLE messages (id TEXT PRIMARY KEY, conv TEXT NOT NULL, sender TEXT NOT NULL, " +
                "created TEXT NOT NULL, ts INTEGER NOT NULL, edited TEXT, unread INTEGER NOT NULL DEFAULT 0, " +
                "notified INTEGER NOT NULL DEFAULT 0, written INTEGER NOT NULL DEFAULT 0, body BLOB NOT NULL)",
        )
        db.execSQL("CREATE INDEX messages_conv ON messages (conv, ts)")
    }

    // Sürüm 1 yalnızca eski imzalı kurulumlarda vardı; o kurulumların üzerine güncelleme yüklenemez.
    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {
        db.execSQL("DROP TABLE IF EXISTS messages")
        onCreate(db)
    }

    fun get(id: String, store: SecureStore): StoredMessage? =
        readableDatabase.rawQuery("SELECT $COLUMNS FROM messages WHERE id = ?", arrayOf(id)).use { c ->
            if (c.moveToFirst()) read(c, store) else null
        }

    fun insert(row: StoredMessage, store: SecureStore) {
        val msg = row.message
        val values = ContentValues().apply {
            put("id", msg.id)
            put("conv", msg.conversationId)
            put("sender", msg.senderId)
            put("created", msg.createdAt)
            // Sunucu zamanı değişken uzunlukta yazar; metin sırası güvenilmez, sayıya çevrilir.
            put("ts", parseMillis(msg.createdAt))
            put("edited", msg.editedAt)
            put("unread", if (row.unread) 1 else 0)
            put("written", row.written)
            put("body", store.sealText(msg.content))
        }
        writableDatabase.insertWithOnConflict("messages", null, values, SQLiteDatabase.CONFLICT_REPLACE)
    }

    /** Metni değiştirir; okunma ve bildirim durumu olduğu gibi kalır. */
    fun update(id: String, content: String, editedAt: String?, written: Long, store: SecureStore) {
        val values = ContentValues().apply {
            put("edited", editedAt)
            put("written", written)
            put("body", store.sealText(content))
        }
        writableDatabase.update("messages", values, "id = ?", arrayOf(id))
    }

    fun delete(id: String) {
        writableDatabase.delete("messages", "id = ?", arrayOf(id))
    }

    fun conversations(): Set<String> =
        readableDatabase.rawQuery("SELECT DISTINCT conv FROM messages", null).use { c ->
            buildSet { while (c.moveToNext()) add(c.getString(0)) }
        }

    fun idsOf(conversationId: String): List<String> =
        readableDatabase.rawQuery("SELECT id FROM messages WHERE conv = ?", arrayOf(conversationId)).use { c ->
            buildList { while (c.moveToNext()) add(c.getString(0)) }
        }

    fun deleteConversation(id: String) {
        writableDatabase.delete("messages", "conv = ?", arrayOf(id))
    }

    /** Sohbetin son `limit` mesajı, eskiden yeniye. */
    fun page(conversationId: String, limit: Int, store: SecureStore): List<StoredMessage> =
        readableDatabase.rawQuery(
            "SELECT $COLUMNS FROM messages WHERE conv = ? ORDER BY ts DESC, rowid DESC LIMIT $limit",
            arrayOf(conversationId),
        ).use { readAll(it, store).reversed() }

    fun unreadCount(conversationId: String): Int =
        readableDatabase.rawQuery(
            "SELECT COUNT(*) FROM messages WHERE conv = ? AND unread = 1", arrayOf(conversationId),
        ).use { c -> if (c.moveToFirst()) c.getInt(0) else 0 }

    fun markRead(conversationId: String) {
        val values = ContentValues().apply { put("unread", 0) }
        writableDatabase.update("messages", values, "conv = ? AND unread = 1", arrayOf(conversationId))
    }

    fun takeUnnotified(store: SecureStore): List<StoredMessage> {
        val out = readableDatabase.rawQuery(
            "SELECT $COLUMNS FROM messages WHERE unread = 1 AND notified = 0 ORDER BY ts, rowid", null,
        ).use { readAll(it, store) }
        val values = ContentValues().apply { put("notified", 1) }
        writableDatabase.update("messages", values, "unread = 1 AND notified = 0", null)
        return out
    }

    fun clear() {
        writableDatabase.delete("messages", null, null)
    }

    private fun readAll(c: Cursor, store: SecureStore): List<StoredMessage> {
        val out = ArrayList<StoredMessage>()
        while (c.moveToNext()) out += read(c, store)
        return out
    }

    private fun read(c: Cursor, store: SecureStore): StoredMessage {
        val written = c.getLong(7)
        val body = if (written > 0) store.openText(c.getBlob(5)) else null
        return StoredMessage(
            message = MessageDto(
                id = c.getString(0),
                conversationId = c.getString(1),
                senderId = c.getString(2),
                content = body ?: E2ee.UNREADABLE,
                createdAt = c.getString(3),
                editedAt = if (c.isNull(4)) null else c.getString(4),
            ),
            unread = c.getInt(6) == 1,
            written = written,
        )
    }

    companion object {
        private const val COLUMNS = "id, conv, sender, created, edited, body, unread, written"

        fun parseMillis(iso: String): Long =
            runCatching { Instant.parse(iso).toEpochMilli() }.getOrDefault(System.currentTimeMillis())
    }
}
