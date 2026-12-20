package com.aykutcincik.mimir.crypto

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import com.aykutcincik.mimir.data.MessageDto
import java.io.File
import java.security.KeyStore
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * Bir kullanıcının bu cihazdaki şifreleme verisi: cihaz durumu ve çözülmüş mesajlar.
 *
 * Olm bir mesajı yalnızca bir kez çözer ve gönderen kendi mesajını çözemez; bu yüzden
 * düz metinler burada saklanır. Her şey, Android Keystore'daki anahtarla sarılmış
 * rastgele anahtarlarla şifrelidir.
 */
internal class SecureStore(context: Context, userId: String) {
    private val dir = File(context.filesDir, "e2ee/$userId").apply { mkdirs() }
    private val keyFile = File(dir, "keys.bin")
    private val stateFile = File(dir, "state.json")
    private val db = PlaintextDb(context.applicationContext, "e2ee-$userId.db")

    /** Bu cihazdaki mesaj geçmişi; gövdeler aynı anahtarla şifreli durur. */
    val messages = MessageDb(context.applicationContext, "messages-$userId.db")

    /** vodozemac durumunu şifreleyen anahtar. */
    val pickleKey: ByteArray
    private val cacheKey: SecretKey

    init {
        val keys = loadKeys() ?: createKeys()
        pickleKey = keys.copyOfRange(0, 32)
        cacheKey = SecretKeySpec(keys, 32, 32, "AES")
    }

    fun readState(): String? = if (stateFile.exists()) stateFile.readText() else null

    fun writeState(state: String) {
        // Yarım yazılmış dosya oturumları bozar; önce yanına yazılıp yeri değiştirilir.
        val tmp = File(dir, "state.json.tmp")
        tmp.writeText(state)
        if (!tmp.renameTo(stateFile)) {
            stateFile.delete()
            tmp.renameTo(stateFile)
        }
    }

    fun plaintextOf(content: String): String? {
        val sealed = db.get(hash(content)) ?: return null
        return runCatching { String(open(cacheKey, sealed), Charsets.UTF_8) }.getOrNull()
    }

    fun remember(content: String, plaintext: String) {
        db.put(hash(content), seal(cacheKey, plaintext.toByteArray(Charsets.UTF_8)))
    }

    fun sealText(text: String): ByteArray = seal(cacheKey, text.toByteArray(Charsets.UTF_8))

    fun openText(sealed: ByteArray): String? =
        runCatching { String(open(cacheKey, sealed), Charsets.UTF_8) }.getOrNull()

    /** Anahtarlar kaybolduğunda eski kayıtlar bir daha açılamaz; temiz başlanır. */
    private fun createKeys(): ByteArray {
        stateFile.delete()
        db.clear()
        messages.clear()
        val keys = ByteArray(64).also { SecureRandom().nextBytes(it) }
        keyFile.writeBytes(seal(wrappingKey(), keys))
        return keys
    }

    private fun loadKeys(): ByteArray? {
        if (!keyFile.exists()) return null
        return runCatching { open(wrappingKey(), keyFile.readBytes()) }
            .getOrNull()
            ?.takeIf { it.size == 64 }
    }

    private fun hash(content: String): ByteArray =
        MessageDigest.getInstance("SHA-256").digest(content.toByteArray(Charsets.UTF_8))

    private companion object {
        const val KEY_ALIAS = "mimir_e2ee_wrap"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_SIZE = 12

        fun wrappingKey(): SecretKey {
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

        fun seal(key: SecretKey, data: ByteArray): ByteArray {
            val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, key) }
            return cipher.iv + cipher.doFinal(data)
        }

        fun open(key: SecretKey, sealed: ByteArray): ByteArray {
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed, 0, IV_SIZE))
            return cipher.doFinal(sealed, IV_SIZE, sealed.size - IV_SIZE)
        }
    }
}

/** Şifreli içeriğin özeti → şifrelenmiş düz metin. */
private class PlaintextDb(context: Context, name: String) : SQLiteOpenHelper(context, name, null, 1) {
    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL("CREATE TABLE plaintext (hash BLOB PRIMARY KEY, body BLOB NOT NULL) WITHOUT ROWID")
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) = Unit

    fun get(hash: ByteArray): ByteArray? =
        readableDatabase.rawQuery("SELECT body FROM plaintext WHERE hash = x'${hex(hash)}'", null).use { c ->
            if (c.moveToFirst()) c.getBlob(0) else null
        }

    fun put(hash: ByteArray, body: ByteArray) {
        val values = ContentValues().apply { put("hash", hash); put("body", body) }
        writableDatabase.insertWithOnConflict("plaintext", null, values, SQLiteDatabase.CONFLICT_REPLACE)
    }

    fun clear() {
        writableDatabase.delete("plaintext", null, null)
    }

    private fun hex(bytes: ByteArray) = bytes.joinToString("") { "%02x".format(it) }
}

/** Cihazdaki mesaj deposu. Kimlikler ve zamanlar açık, mesaj gövdesi şifrelidir. */
internal class MessageDb(context: Context, name: String) : SQLiteOpenHelper(context, name, null, 1) {
    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            "CREATE TABLE messages (id TEXT PRIMARY KEY, conv TEXT NOT NULL, sender TEXT NOT NULL, " +
                "created TEXT NOT NULL, ts INTEGER NOT NULL, edited TEXT, unread INTEGER NOT NULL DEFAULT 0, " +
                "notified INTEGER NOT NULL DEFAULT 0, body BLOB NOT NULL)",
        )
        db.execSQL("CREATE INDEX messages_conv ON messages (conv, ts)")
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) = Unit

    fun get(id: String, store: SecureStore): MessageDto? =
        readableDatabase.rawQuery("SELECT $COLUMNS FROM messages WHERE id = ?", arrayOf(id)).use { c ->
            if (c.moveToFirst()) read(c, store) else null
        }

    fun put(msg: MessageDto, unread: Boolean, store: SecureStore) {
        val values = ContentValues().apply {
            put("id", msg.id)
            put("conv", msg.conversationId)
            put("sender", msg.senderId)
            put("created", msg.createdAt)
            // Sunucu zamanı değişken uzunlukta yazar; metin sırası güvenilmez, sayıya çevrilir.
            put("ts", runCatching { java.time.Instant.parse(msg.createdAt).toEpochMilli() }.getOrDefault(System.currentTimeMillis()))
            put("edited", msg.editedAt)
            put("unread", if (unread) 1 else 0)
            put("notified", 0)
            put("body", store.sealText(msg.content))
        }
        writableDatabase.insertWithOnConflict("messages", null, values, SQLiteDatabase.CONFLICT_REPLACE)
    }

    fun delete(id: String) {
        writableDatabase.delete("messages", "id = ?", arrayOf(id))
    }

    /** Sohbetin son `limit` mesajı, eskiden yeniye. */
    fun page(conversationId: String, limit: Int, store: SecureStore): List<MessageDto> =
        readableDatabase.rawQuery(
            "SELECT $COLUMNS FROM messages WHERE conv = ? ORDER BY ts DESC, rowid DESC LIMIT $limit",
            arrayOf(conversationId),
        ).use { c ->
            val out = ArrayList<MessageDto>()
            while (c.moveToNext()) out += read(c, store)
            out.reversed()
        }

    fun unreadCount(conversationId: String): Int =
        readableDatabase.rawQuery(
            "SELECT COUNT(*) FROM messages WHERE conv = ? AND unread = 1", arrayOf(conversationId),
        ).use { c -> if (c.moveToFirst()) c.getInt(0) else 0 }

    fun markRead(conversationId: String) {
        val values = ContentValues().apply { put("unread", 0) }
        writableDatabase.update("messages", values, "conv = ? AND unread = 1", arrayOf(conversationId))
    }

    fun takeUnnotified(store: SecureStore): List<MessageDto> {
        val out = readableDatabase.rawQuery(
            "SELECT $COLUMNS FROM messages WHERE unread = 1 AND notified = 0 ORDER BY ts, rowid", null,
        ).use { c ->
            val list = ArrayList<MessageDto>()
            while (c.moveToNext()) list += read(c, store)
            list
        }
        val values = ContentValues().apply { put("notified", 1) }
        writableDatabase.update("messages", values, "unread = 1 AND notified = 0", null)
        return out
    }

    fun clear() {
        writableDatabase.delete("messages", null, null)
    }

    private fun read(c: android.database.Cursor, store: SecureStore) = MessageDto(
        id = c.getString(0),
        conversationId = c.getString(1),
        senderId = c.getString(2),
        content = store.openText(c.getBlob(5)) ?: E2ee.UNREADABLE,
        createdAt = c.getString(3),
        editedAt = if (c.isNull(4)) null else c.getString(4),
    )

    private companion object {
        const val COLUMNS = "id, conv, sender, created, edited, body"
    }
}
