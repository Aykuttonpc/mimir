package com.aykutcincik.mimir.crypto

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.aykutcincik.mimir.crypto.ffi.CryptoMachine
import com.aykutcincik.mimir.crypto.ffi.Envelope
import com.aykutcincik.mimir.data.EncryptedContent
import java.io.File
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Yerel kitaplık, Keystore ve disk birlikte: iki cihaz arasında mesaj ve yeniden açılış. */
@RunWith(AndroidJUnit4::class)
class SecureStoreTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val users = listOf("test-ali", "test-berk")

    @After
    fun temizle() {
        users.forEach {
            File(context.filesDir, "e2ee/$it").deleteRecursively()
            context.deleteDatabase("e2ee-$it.db")
        }
    }

    @Test
    fun mesaj_sifrelenir_ve_yeniden_acilista_cozulur() {
        val aliStore = SecureStore(context, "test-ali")
        val berkStore = SecureStore(context, "test-berk")
        val ali = CryptoMachine.create()
        val berk = CryptoMachine.create()

        val otk = berk.generateOneTimeKeys(1u).single()
        berk.markKeysAsPublished()
        val berkKeys = berk.identityKeys()
        ali.startSession(berkKeys.curve25519, berkKeys.ed25519, otk.key, otk.signature)

        val text = "selam, şifreli dünya 👋"
        val envelope = ali.encrypt(berkKeys.curve25519, text)
        val content = EncryptedContent(
            ali.identityKeys().curve25519, berkKeys.curve25519, envelope.kind.toInt(), envelope.body,
        ).encode()
        assertTrue(EncryptedContent.isEncrypted(content))
        aliStore.remember(content, text)
        aliStore.writeState(ali.exportState(aliStore.pickleKey))
        berkStore.writeState(berk.exportState(berkStore.pickleKey))

        // Uygulama kapanıp açılmış gibi: her şey diskten ve Keystore'dan geri gelir.
        val reopened = SecureStore(context, "test-berk")
        assertArrayEquals(berkStore.pickleKey, reopened.pickleKey)
        val restored = CryptoMachine.restore(reopened.readState()!!, reopened.pickleKey)
        val wire = EncryptedContent.decode(content)!!
        assertEquals(text, restored.decrypt(wire.sender, Envelope(wire.kind.toUByte(), wire.body)))

        // Gönderen kendi mesajını çözemez; metni saklanan kayıttan okur.
        assertEquals(text, SecureStore(context, "test-ali").plaintextOf(content))
        assertNull(reopened.plaintextOf(content))
    }
}
