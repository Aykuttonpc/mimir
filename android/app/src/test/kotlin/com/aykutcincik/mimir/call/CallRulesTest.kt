package com.aykutcincik.mimir.call

import com.aykutcincik.mimir.call.media.fitWithin
import com.aykutcincik.mimir.call.webrtc.audio.AudioRoute.BLUETOOTH
import com.aykutcincik.mimir.call.webrtc.audio.AudioRoute.EARPIECE
import com.aykutcincik.mimir.call.webrtc.audio.AudioRoute.SPEAKER
import com.aykutcincik.mimir.call.webrtc.audio.AudioRoute.WIRED
import com.aykutcincik.mimir.call.webrtc.audio.nextRoute
import com.aykutcincik.mimir.call.webrtc.session.CallSession
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class CallRulesTest {
    private val phone = listOf(SPEAKER, EARPIECE)

    @Test
    fun `kulaklik takilinca ses ona gecer`() {
        assertEquals(BLUETOOTH, nextRoute(phone, phone + BLUETOOTH, SPEAKER))
        assertEquals(WIRED, nextRoute(phone, phone + BLUETOOTH + WIRED, EARPIECE))
        assertEquals(WIRED, nextRoute(phone + BLUETOOTH, phone + BLUETOOTH + WIRED, BLUETOOTH))
    }

    @Test
    fun `kulaklik cikinca hoparlore donulur`() {
        assertEquals(SPEAKER, nextRoute(phone + BLUETOOTH, phone, BLUETOOTH))
        assertEquals(EARPIECE, nextRoute(listOf(EARPIECE, WIRED), listOf(EARPIECE), WIRED))
        assertNull(nextRoute(phone, emptyList(), SPEAKER))
    }

    @Test
    fun `secilen yol aygitlar degismedikce korunur`() {
        assertEquals(EARPIECE, nextRoute(phone, phone, EARPIECE))
        assertEquals(EARPIECE, nextRoute(phone + BLUETOOTH, phone, EARPIECE))
        assertEquals(SPEAKER, nextRoute(emptyList(), phone, null))
    }

    @Test
    fun `paylasilan ekranin uzun kenari sinirlanir`() {
        assertEquals(576 to 1280, fitWithin(1080, 2400, 1280))
        assertEquals(1280 to 576, fitWithin(2400, 1080, 1280))
        assertEquals(640 to 360, fitWithin(640, 360, 1280))
        assertEquals(1280 to 1280, fitWithin(0, 0, 1280))
        val (width, height) = fitWithin(1081, 2341, 1280)
        assertEquals(0, width % 2 + height % 2)
    }

    @Test
    fun `bildirim neyin acik oldugunu soyler`() {
        assertEquals("Aramadasın", ongoingText(Ongoing("Ekip", true)))
        assertEquals("Aramadasın, kameran açık, mikrofonun kapalı", ongoingText(Ongoing("Ekip", true, muted = true, camera = true)))
        assertEquals("Ekranın paylaşılıyor", ongoingText(Ongoing("Ekip", true, screen = true)))
    }

    @Test
    fun `arama yokken bildirim yok`() {
        assertNull(ongoing(CallSession.State.Idle, false, CallSession.Shown.NOTHING, null))
        assertNull(ongoing(CallSession.State.Ended("bitti"), false, CallSession.Shown.NOTHING, null))
    }
}
