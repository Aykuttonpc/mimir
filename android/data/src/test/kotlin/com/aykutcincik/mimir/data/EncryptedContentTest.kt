package com.aykutcincik.mimir.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class EncryptedContentTest {
    @Test
    fun kodlanan_icerik_geri_cozulur() {
        val original = EncryptedContent(sender = "gönderen", recipient = "alıcı", kind = 0, body = "AbC/+")
        val content = original.encode()
        assertTrue(EncryptedContent.isEncrypted(content))
        assertEquals(original, EncryptedContent.decode(content))
    }

    @Test
    fun duz_metin_sifreli_sayilmaz() {
        assertFalse(EncryptedContent.isEncrypted("merhaba"))
        assertFalse(EncryptedContent.isEncrypted(null))
        assertNull(EncryptedContent.decode("merhaba"))
        assertNull(EncryptedContent.decode(EncryptedContent.PREFIX + "{bozuk"))
    }
}
