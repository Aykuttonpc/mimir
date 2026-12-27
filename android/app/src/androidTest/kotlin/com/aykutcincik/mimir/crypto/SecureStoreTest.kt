package com.aykutcincik.mimir.crypto

import android.graphics.Bitmap
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.aykutcincik.mimir.crypto.ffi.ClaimedKey
import com.aykutcincik.mimir.crypto.ffi.CryptoMachine
import com.aykutcincik.mimir.crypto.ffi.DirectoryDevice
import com.aykutcincik.mimir.crypto.ffi.Item
import com.aykutcincik.mimir.crypto.ffi.ItemKind
import com.aykutcincik.mimir.crypto.ffi.bodyPreview
import com.aykutcincik.mimir.crypto.ffi.isSealed
import com.aykutcincik.mimir.crypto.ffi.openPhoto
import com.aykutcincik.mimir.crypto.ffi.photoBody
import com.aykutcincik.mimir.crypto.ffi.sealPhoto
import com.aykutcincik.mimir.data.MessageDto
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.ByteArrayOutputStream
import java.io.File

/** Yerel kitaplık, Keystore ve disk birlikte: iki cihaz arasında mesaj ve yeniden açılış. */
@RunWith(AndroidJUnit4::class)
class SecureStoreTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @After
    fun temizle() = listOf(ALI, BERK).forEach { SecureStore.wipe(context, it) }

    @Test
    fun mesaj_sifrelenir_ve_yeniden_acilista_cozulur() {
        val berkStore = SecureStore(context, BERK)
        val ali = CryptoMachine.create(ALI)
        val berk = CryptoMachine.create(BERK)
        ali.updateDirectory(BERK, listOf(berk.listed()))
        berk.updateDirectory(ALI, listOf(ali.listed()))

        val key = berk.generateOneTimeKeys(1u).single()
        berk.markKeysAsPublished()
        ali.openSession(BERK, ClaimedKey(berk.identityKeys().curve25519, key.key, key.signature))

        val text = "selam, şifreli dünya 👋"
        val content = ali.seal(BERK, Item(ItemKind.MESSAGE, CONVERSATION, MESSAGE, text, 1_000), null)
        assertTrue(isSealed(content))
        berkStore.writeState(berk.exportState(berkStore.pickleKey))
        val pickleKey = berkStore.pickleKey
        berkStore.close()

        // Uygulama kapanıp açılmış gibi: her şey diskten ve Keystore'dan geri gelir.
        val reopened = SecureStore(context, BERK)
        assertArrayEquals(pickleKey, reopened.pickleKey)
        val restored = CryptoMachine.restore(reopened.readState()!!, reopened.pickleKey)
        val opened = restored.open(ALI, CONVERSATION, MESSAGE, content)
        assertEquals(text, opened.body)

        val row = MessageDto(MESSAGE, CONVERSATION, ALI, opened.body, "2026-12-26T10:00:00Z")
        reopened.messages.insert(StoredMessage(row, true, opened.sentAtMs), reopened)
        assertEquals(text, reopened.messages.get(MESSAGE, reopened)?.message?.content)
        reopened.close()
    }

    @Test
    fun fotograf_diskte_sifreli_durur_ve_mesajla_yonetilir() {
        val store = SecureStore(context, ALI)
        val jpeg = ByteArray(50_000) { (it % 251).toByte() }
        assertEquals(PhotoFiles.Saved.Unknown, store.photos.get(MESSAGE))
        store.photos.put(MESSAGE, jpeg)
        val file = File(context.filesDir, "e2ee/$ALI/photos/$MESSAGE")
        assertTrue(file.length() > jpeg.size)
        assertFalse(file.readBytes().copyOfRange(12, 12 + jpeg.size).contentEquals(jpeg))
        store.close()

        val reopened = SecureStore(context, ALI)
        assertArrayEquals(jpeg, (reopened.photos.get(MESSAGE) as PhotoFiles.Saved.Here).jpeg)
        reopened.photos.put(MESSAGE, null)
        assertEquals(PhotoFiles.Saved.Gone, reopened.photos.get(MESSAGE))
        reopened.photos.delete(MESSAGE)
        assertFalse(file.exists())
        // Sunucunun verdiği kimlik dosya yolu olamaz.
        reopened.photos.put("../state.json", jpeg)
        assertEquals(PhotoFiles.Saved.Gone, reopened.photos.get("../state.json"))
        reopened.close()
    }

    @Test
    fun fotograf_muhurlenip_acilir() {
        val bitmap = Bitmap.createBitmap(64, 48, Bitmap.Config.ARGB_8888)
        val out = ByteArrayOutputStream()
        bitmap.compress(Bitmap.CompressFormat.JPEG, 90, out)
        val sealed = sealPhoto(out.toByteArray())
        val note = photoNote(photoBody(sealed.note.copy(id = MESSAGE)))!!
        assertEquals(64u, note.width)
        assertArrayEquals(sealed.photo, openPhoto(note, sealed.data))
        assertEquals("Fotoğraf", bodyPreview(photoBody(note)))
    }

    private fun CryptoMachine.listed(): DirectoryDevice {
        val keys = identityKeys()
        return DirectoryDevice(keys.curve25519, keys.ed25519, registrationSignature(), null)
    }

    private companion object {
        const val ALI = "11111111-1111-1111-1111-111111111111"
        const val BERK = "22222222-2222-2222-2222-222222222222"
        const val CONVERSATION = "33333333-3333-3333-3333-333333333333"
        const val MESSAGE = "44444444-4444-4444-4444-444444444444"
    }
}
