package com.aykutcincik.mimir.call.group

import com.aykutcincik.mimir.crypto.ffi.ItemKind
import com.aykutcincik.mimir.crypto.ffi.Source
import com.aykutcincik.mimir.data.ApiResult
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class GroupCallWireTest {
    private val event = JSONObject()
        .put("conversationId", "SOHBET").put("fromUserId", "ali")
        .put("fromSessionId", "S-ALI").put("toSessionId", "S-BEN")

    private fun body(from: String = "s-ali", to: String = "s-ben", type: String = "offer") =
        GroupCallWire.wrap(from, to, """{"type":"$type","v":3}""")

    private fun unwrap(kind: ItemKind = ItemKind.CALL_OFFER, conversation: String = "sohbet", body: String = body()) =
        GroupCallWire.unwrap(event, kind, conversation, body)

    @Test
    fun `gercek sinyal acilir`() {
        val signal = unwrap()
        assertNotNull(signal)
        assertEquals("ali", signal!!.fromUser)
        assertEquals("S-ALI", signal.fromSession)
        assertEquals("S-BEN", signal.toSession)
        assertEquals("offer", JSONObject(signal.body).getString("type"))
        assertNotNull(unwrap(ItemKind.CALL_ANSWER, body = body(type = "answer")))
        assertNotNull(unwrap(ItemKind.CALL_ICE, body = body(type = "state")))
    }

    @Test
    fun `baska aramadan ya da kisiden yapistirilan sinyal reddedilir`() {
        assertNull(unwrap(conversation = "baska"))
        assertNull(unwrap(body = body(from = "s-veli")))
        assertNull(unwrap(body = body(to = "s-eski")))
    }

    @Test
    fun `turu zarfiyla uyusmayan ya da bozuk sinyal reddedilir`() {
        assertNull(unwrap(ItemKind.CALL_ANSWER))
        assertNull(unwrap(body = "bozuk"))
        assertNull(unwrap(body = """{"from":"s-ali","to":"s-ben"}"""))
        event.put("fromSessionId", "")
        assertNull(unwrap(body = body(from = "")))
    }

    @Test
    fun `katilanlar eksik alanlarla da okunur`() {
        val people = callState("""{"participants":[{"userId":"u","username":"ali","sessionId":"s","muted":true,"camera":true},{"sessionId":"x"}]}""")
        assertEquals(2, people.size)
        assertTrue(people[0].muted && people[0].camera && !people[0].screen)
        assertEquals("", people[1].username)
        assertTrue(callState("null").isEmpty())
        assertTrue(callState("{}").isEmpty())
    }

    @Test
    fun `yeri alinan ya da biten oturum geri donmez`() {
        assertEquals(BeatReply.Refused("replaced"), beatReply(ApiResult.Error(404, "replaced")))
        assertEquals(BeatReply.Refused("ended"), beatReply(ApiResult.Error(404, "ended")))
        assertEquals(BeatReply.Gone, beatReply(ApiResult.Error(404)))
        assertEquals(BeatReply.Gone, beatReply(ApiResult.Error(404, "baska")))
        assertEquals(BeatReply.Refused("camera_full"), beatReply(ApiResult.Error(409, "camera_full")))
        assertEquals(BeatReply.Failed, beatReply(ApiResult.Error(409, "replaced")))
        assertEquals(BeatReply.Failed, beatReply(ApiResult.Failure(Exception("ağ yok"))))
    }

    @Test
    fun `ret nedenleri kullanicinin dilinde`() {
        assertEquals("Aynı anda en fazla 4 kamera açılabilir.", refusalText(Source.CAMERA, "camera_full"))
        assertEquals("Şu anda başka biri ekranını paylaşıyor.", refusalText(Source.SCREEN, "screen_busy"))
        assertEquals("Kamera açılamadı.", refusalText(Source.CAMERA, "failed"))
        assertEquals("Ekran paylaşımı başlatılamadı.", refusalText(Source.SCREEN, "failed"))
    }
}
