package com.aykutcincik.mimir.call

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RingBookTest {
    private var clock = 0L
    private val book = RingBook { clock }
    private val ali = RingingCall("S-ALI", "ali", "ali", 100)
    private val berk = RingingCall("s-berk", "berk", "berk", 200)

    @Test
    fun `ayni arama iki yoldan gelince bir kez calar`() {
        book.add(ali)
        assertTrue(book.list(listOf(ali.copy(conversationId = "s-ali"), berk)).isEmpty())
        assertEquals(listOf(ali, berk), book.calls)
    }

    @Test
    fun `kapanan arama gec gelen listeyle yeniden calmaz`() {
        book.add(ali)
        assertEquals(ali, book.close("s-ali"))
        book.list(listOf(ali))
        book.add(ali)
        assertTrue(book.calls.isEmpty())
        assertNull(book.close("s-ali"))
    }

    @Test
    fun `kapatip yeniden arayan calar`() {
        book.add(ali)
        book.close("s-ali")
        val again = ali.copy(atMs = 300)
        book.add(again)
        assertEquals(listOf(again), book.calls)
        val third = ali.copy(atMs = 400)
        book.add(third)
        assertEquals(listOf(third), book.calls)
    }

    @Test
    fun `listeden dusenin nedeni sonradan ogrenilebilir`() {
        book.add(ali)
        assertEquals(listOf(ali), book.list(emptyList()))
        assertTrue(book.calls.isEmpty())
        assertEquals(ali, book.close("s-ali"))
        assertFalse("nedeni öğrenilen arama bir daha bildirildi", book.unexplained(ali))

        book.add(berk)
        book.list(emptyList())
        assertTrue(book.unexplained(berk))
        assertFalse(book.unexplained(berk))
    }

    @Test
    fun `sunucuya ulasilamasa da zil susar`() {
        book.add(ali)
        clock = 20_000
        book.add(berk)
        assertTrue(book.expire().isEmpty())
        clock = RingBook.RING_MS
        assertEquals(listOf(ali), book.expire())
        assertEquals(listOf(berk), book.calls)
    }

    @Test
    fun `sunucunun listesi okunur`() {
        val body = """[{"conversationId":"s","callerId":"u","callerUsername":"ali","atMs":1798000000000},{"callerId":"eksik"}]"""
        assertEquals(listOf(RingingCall("s", "u", "ali", 1_798_000_000_000)), ringingCalls(body))
        assertEquals(emptyList<RingingCall>(), ringingCalls("[]"))
        assertNull(ringingCalls("null"))
        assertNull(ringingCalls("bozuk"))
        assertNull(ringingCall(JSONObject()))
    }

    @Test
    fun `biten arama nedeniyle soylenir`() {
        assertEquals("ali aramayı reddetti.", settledText("declined", "ali"))
        assertEquals("ali yanıt vermedi.", settledText("missed", "ali"))
        assertEquals("ali ile arama bitti.", settledText("ended", "ali"))
        assertNull(settledText("answered", "ali"))
    }
}
