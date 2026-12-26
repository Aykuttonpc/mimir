package com.aykutcincik.mimir.data

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SendPolicyTest {
    @Test
    fun birebir_sohbet_duz_gonderilmez() {
        assertFalse(SendPolicy.allowsPlaintext(isGroup = false, knownDirect = false))
        assertFalse(SendPolicy.allowsPlaintext(isGroup = false, knownDirect = true))
    }

    @Test
    fun sunucu_birebir_sohbeti_grup_gosterirse_duz_gonderilmez() {
        assertFalse(SendPolicy.allowsPlaintext(isGroup = true, knownDirect = true))
    }

    @Test
    fun grup_sohbeti_simdilik_duz_gider() {
        assertTrue(SendPolicy.allowsPlaintext(isGroup = true, knownDirect = false))
    }
}
