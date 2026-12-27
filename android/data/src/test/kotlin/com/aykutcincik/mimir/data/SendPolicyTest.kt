package com.aykutcincik.mimir.data

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SendPolicyTest {
    @Test
    fun birebir_sohbet_duz_gonderilmez() {
        assertFalse(SendPolicy.allowsPlaintext(isGroup = false, knownDirect = false, encrypted = false))
        assertFalse(SendPolicy.allowsPlaintext(isGroup = false, knownDirect = true, encrypted = false))
    }

    @Test
    fun sunucu_birebir_sohbeti_grup_gosterirse_duz_gonderilmez() {
        assertFalse(SendPolicy.allowsPlaintext(isGroup = true, knownDirect = true, encrypted = false))
    }

    @Test
    fun sifreli_gruba_duz_gonderilmez() {
        assertFalse(SendPolicy.allowsPlaintext(isGroup = true, knownDirect = false, encrypted = true))
        assertFalse(SendPolicy.allowsPlaintext(isGroup = false, knownDirect = false, encrypted = true))
    }

    @Test
    fun sifrelenmemis_grup_duz_gider() {
        assertTrue(SendPolicy.allowsPlaintext(isGroup = true, knownDirect = false, encrypted = false))
    }
}
