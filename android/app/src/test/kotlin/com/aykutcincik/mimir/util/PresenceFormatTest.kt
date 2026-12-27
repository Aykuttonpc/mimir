package com.aykutcincik.mimir.util

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.Instant
import java.time.ZoneOffset

class PresenceFormatTest {
    private val now = Instant.parse("2026-12-27T12:00:00Z")
    private fun at(iso: String) = PresenceFormat.messageTime(iso, ZoneOffset.ofHours(3), now)

    @Test
    fun `mesaj saati cihazin saat diliminde yazilir`() {
        assertEquals("09:05", at("2026-12-27T06:05:00Z"))
        // Dün 21:30 UTC, Türkiye'de bugündür.
        assertEquals("00:30", at("2026-12-26T21:30:00Z"))
    }

    @Test
    fun `eski mesajda gun ve gerekirse yil da yazilir`() {
        assertTrue(at("2026-12-25T06:05:00Z").startsWith("25 "))
        assertTrue("2024" in at("2024-12-25T06:05:00Z"))
        assertEquals("", at("bozuk"))
    }
}
