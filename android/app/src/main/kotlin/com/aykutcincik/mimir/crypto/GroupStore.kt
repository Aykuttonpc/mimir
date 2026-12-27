package com.aykutcincik.mimir.crypto

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import com.aykutcincik.mimir.crypto.ffi.StatePart
import org.json.JSONObject

/**
 * Şifreli grupların durumu. Parçaların içeriğini çekirdek, cihaz durumuyla aynı anahtarla
 * şifreleyip verir; burada yalnızca saklanır.
 */
internal class GroupStore(context: Context, name: String) : SQLiteOpenHelper(context, name, null, 1) {
    init {
        // Geri alınmış ya da yarım bir durum aynı anahtarı ikinci kez kullandırır; her yazma diske inmeli.
        setWriteAheadLoggingEnabled(false)
    }

    override fun onConfigure(db: SQLiteDatabase) {
        db.rawQuery("PRAGMA synchronous = FULL", null).use { it.moveToFirst() }
    }

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL("CREATE TABLE parts (name TEXT PRIMARY KEY, value TEXT NOT NULL)")
        db.execSQL("CREATE TABLE names (id INTEGER PRIMARY KEY, body BLOB NOT NULL)")
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) = Unit

    fun parts(): List<StatePart> =
        readableDatabase.rawQuery("SELECT name, value FROM parts", null).use { c ->
            buildList { while (c.moveToNext()) add(StatePart(c.getString(0), c.getString(1))) }
        }

    /** Parçalar birbirine bağlıdır: ya hepsi yazılır ya hiçbiri. */
    fun save(parts: List<StatePart>) = inTransaction { db ->
        for (part in parts) {
            val value = part.value
            if (value == null) {
                db.delete("parts", "name = ?", arrayOf(part.name))
            } else {
                val row = ContentValues().apply {
                    put("name", part.name)
                    put("value", value)
                }
                db.insertWithOnConflictOrThrow("parts", row)
            }
        }
    }

    /** Gruptan ayrılmış kişilerin adı sunucudan bir daha öğrenilemez. */
    fun names(store: SecureStore): Map<String, String> {
        val text = readableDatabase.rawQuery("SELECT body FROM names WHERE id = 1", null).use { c ->
            if (c.moveToFirst()) store.openText(c.getBlob(0)) else null
        } ?: return emptyMap()
        val json = JSONObject(text)
        return buildMap { json.keys().forEach { put(it, json.getString(it)) } }
    }

    fun rememberNames(names: Map<String, String>, store: SecureStore) {
        val row = ContentValues().apply {
            put("id", 1)
            put("body", store.sealText(JSONObject(names).toString()))
        }
        writableDatabase.insertWithOnConflictOrThrow("names", row)
    }

    fun clear() = inTransaction { db ->
        db.delete("parts", null, null)
        db.delete("names", null, null)
    }

    // insertWithOnConflict hatayı -1 ile bildirebilir; sessiz kalırsa anahtar durumu eskir.
    private fun SQLiteDatabase.insertWithOnConflictOrThrow(table: String, row: ContentValues) {
        check(insertWithOnConflict(table, null, row, SQLiteDatabase.CONFLICT_REPLACE) >= 0) { "$table yazılamadı" }
    }

    private inline fun inTransaction(block: (SQLiteDatabase) -> Unit) {
        val db = writableDatabase
        db.beginTransaction()
        try {
            block(db)
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
    }
}
