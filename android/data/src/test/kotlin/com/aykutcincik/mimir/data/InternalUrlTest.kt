package com.aykutcincik.mimir.data

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class InternalUrlTest {
    @Test
    fun yalnizca_ic_ag_adresi_kabul_edilir() {
        listOf("http://10.42.0.60:3000", "https://192.168.1.5/d/sunucu", "http://172.16.0.1")
            .forEach { assertTrue(it, isInternalUrl(it)) }
        listOf(
            "", "10.42.0.60", "file:///etc/passwd", "http://8.8.8.8", "https://ornek.com", "http://127.0.0.1",
            "http://10.42.0.60@ornek.com", "http://10.42.0.60.ornek.com", "http://10.42.0.60\\@ornek.com/",
            "http://10.42.0.60 ornek", "http://10.42.0.60?@ornek.com", "http://10.42.0.999", "http://172.32.0.1",
        ).forEach { assertFalse(it, isInternalUrl(it)) }
    }
}
