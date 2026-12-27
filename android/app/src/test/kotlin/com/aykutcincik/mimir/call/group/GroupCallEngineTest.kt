package com.aykutcincik.mimir.call.group

import com.aykutcincik.mimir.crypto.ffi.CallAction
import com.aykutcincik.mimir.crypto.ffi.CallCoreInterface
import com.aykutcincik.mimir.crypto.ffi.CallEvent
import com.aykutcincik.mimir.crypto.ffi.CallView
import com.aykutcincik.mimir.crypto.ffi.LinkState
import com.aykutcincik.mimir.crypto.ffi.Participant
import com.aykutcincik.mimir.crypto.ffi.SendOutcome
import com.aykutcincik.mimir.crypto.ffi.SendPlan
import com.aykutcincik.mimir.crypto.ffi.SignalKind
import com.aykutcincik.mimir.crypto.ffi.Source
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Çekirdeğin kararlarını uygulayan taraf; kuralların kendisi crypto/tests/call.rs'te sınanır. */
@OptIn(ExperimentalCoroutinesApi::class)
class GroupCallEngineTest {
    private class Core(val session: String, val muted: Boolean) : CallCoreInterface {
        val events = ArrayList<CallEvent>()
        val answers = ArrayDeque<List<CallAction>>()
        var closed = false

        override fun handle(event: CallEvent, nowMs: Long): List<CallAction> {
            check(!closed)
            events += event
            return if (event == CallEvent.Tick) emptyList() else answers.removeFirstOrNull().orEmpty()
        }

        override fun plan(): List<SendPlan> = emptyList()
        override fun view() = CallView(muted, false, false, false, false, emptyList(), null)
    }

    private class Server : GroupCallServer {
        val calls = ArrayList<String>()
        var joins: suspend () -> JoinReply = { JoinReply.Joined(emptyList()) }
        var beats: suspend () -> BeatReply = { BeatReply.Alive(emptyList()) }
        var sends: suspend () -> SendOutcome = { SendOutcome.SENT }

        override suspend fun join(session: String): JoinReply {
            calls += "join $session"
            return joins()
        }

        override suspend fun beat(session: String, muted: Boolean, camera: Boolean, screen: Boolean): BeatReply {
            calls += "beat $session"
            return beats()
        }

        override suspend fun leave(session: String) { calls += "leave $session" }

        override suspend fun send(session: String, toUser: String, toSession: String, kind: SignalKind, body: String): SendOutcome {
            calls += "send $toSession $kind $body"
            return sends()
        }
    }

    private class Link(val onState: (LinkState) -> Unit) : MediaLink {
        var closed = false
        var fails = false
        override val video: LinkVideo? = null
        override suspend fun offer() = if (fails) error("olmadı") else "teklif"
        override suspend fun answer(sdp: String) = if (fails) error("olmadı") else "yanıt:$sdp"
        override suspend fun accept(sdp: String) { if (fails) error("olmadı") }
        override fun send(plan: SendPlan) = Unit
        override suspend fun level() = 0.0
        override fun close() { closed = true }
    }

    private class Media : GroupMedia {
        val links = ArrayList<Link>()
        val calls = ArrayList<String>()
        var fails = false
        var starts: suspend () -> Boolean = { true }
        var quiet = false
        var deafened = false
        var closed = false

        override fun link(onState: (LinkState) -> Unit) = Link(onState).also {
            it.fails = fails
            links += it
        }

        override suspend fun start(source: Source): Boolean {
            calls += "start $source"
            return starts()
        }

        override fun stop(source: Source) { calls += "stop $source" }
        override fun setMuted(muted: Boolean) { quiet = muted }
        override fun setDeaf(deaf: Boolean) { deafened = deaf }
        override suspend fun ownLevel() = 0.0
        override fun close() { closed = true }
    }

    private val server = Server()
    private val media = Media()
    private val cores = ArrayList<Core>()
    private val refused = ArrayList<String>()

    private fun TestScope.engine() = GroupCallEngine(
        server, media, { session, muted -> Core(session, muted).also { cores += it } },
        backgroundScope, { testScheduler.currentTime }, { "s${cores.size + 1}" },
    ).also { it.onRefused = { source, code -> refused += "$source $code" } }

    /** Aramaya girer; çekirdeğin sonraki olaya vereceği cevap [answer]. */
    private fun TestScope.joined(vararg answer: CallAction): GroupCallEngine {
        val engine = engine()
        engine.start()
        runCurrent()
        cores.last().answers.addLast(answer.toList())
        return engine
    }

    private inline fun <reified T : CallEvent> last() = cores.last().events.filterIsInstance<T>().last()

    @Test
    fun `teklif hazirlanir ve gonderilir`() = runTest {
        val engine = joined(CallAction.CreateOffer(7, "karsi"))
        assertFalse(engine.state.value.joining)
        engine.roster(emptyList())
        runCurrent()
        assertEquals(CallEvent.LocalSdp(7, "teklif"), last<CallEvent.LocalSdp>())

        cores.last().answers.addLast(listOf(CallAction.Send(3, "ali", "karsi", SignalKind.OFFER, "{}")))
        media.links.single().onState(LinkState.CONNECTED)
        runCurrent()
        assertEquals(CallEvent.Link(7, LinkState.CONNECTED), last<CallEvent.Link>())
        assertTrue("send karsi OFFER {}" in server.calls)
        assertEquals(CallEvent.SendDone(3, SendOutcome.SENT), last<CallEvent.SendDone>())
    }

    @Test
    fun `yanit hazirlanamazsa cekirdek ogrenir`() = runTest {
        media.fails = true
        val engine = joined(CallAction.CreateAnswer(1, "karsi", "uzak"))
        engine.roster(emptyList())
        runCurrent()
        assertEquals(CallEvent.LocalSdpFailed(1), last<CallEvent.LocalSdpFailed>())

        cores.last().answers.addLast(listOf(CallAction.ApplyAnswer(1, "yanıt")))
        engine.roster(emptyList())
        runCurrent()
        assertEquals(CallEvent.Link(1, LinkState.FAILED), last<CallEvent.Link>())
    }

    @Test
    fun `sunucuya ulasilamayan sinyal basarisiz sayilir`() = runTest {
        server.sends = { error("ağ yok") }
        val engine = joined(CallAction.Send(1, "ali", "karsi", SignalKind.STATE, "{}"))
        engine.roster(emptyList())
        runCurrent()
        assertEquals(CallEvent.SendDone(1, SendOutcome.FAILED), last<CallEvent.SendDone>())
    }

    @Test
    fun `sunucu yanitlari cekirdege dogru gecer`() = runTest {
        val engine = joined()
        val expected = listOf<Pair<suspend () -> BeatReply, CallEvent>>(
            suspend { BeatReply.Alive(emptyList()) } to CallEvent.BeatOk(1, emptyList()),
            suspend { BeatReply.Refused("camera_full") } to CallEvent.BeatRefused(1, "camera_full"),
            suspend { BeatReply.Gone } to CallEvent.BeatGone(1),
            suspend { BeatReply.Failed } to CallEvent.BeatFailed(1),
            suspend { error("ağ yok") } to CallEvent.BeatFailed(1),
        )
        cores.last().answers.clear()
        for ((reply, event) in expected) {
            server.beats = reply
            cores.last().answers.addLast(listOf(CallAction.Beat(1, false, true, false)))
            engine.roster(emptyList())
            runCurrent()
            assertEquals(event, cores.last().events.last { it != CallEvent.Tick })
        }
    }

    @Test
    fun `acilamayan kamera geri alinir ve soylenir`() = runTest {
        media.starts = { false }
        val engine = joined(CallAction.Start(Source.CAMERA))
        engine.setCamera(true)
        runCurrent()
        assertEquals(CallEvent.SetCamera(false), last<CallEvent.SetCamera>())
        assertEquals(listOf("CAMERA failed"), refused)
    }

    @Test
    fun `baslarken vazgecilen ekran acik kalmaz`() = runTest {
        val gate = CompletableDeferred<Boolean>()
        media.starts = { gate.await() }
        val engine = joined(CallAction.Start(Source.SCREEN))
        engine.setScreen(true)
        runCurrent()
        cores.last().answers.addLast(listOf(CallAction.Stop(Source.SCREEN)))
        engine.setScreen(false)
        runCurrent()
        gate.complete(true)
        runCurrent()
        assertEquals("stop SCREEN", media.calls.last())
        assertEquals(2, media.calls.count { it == "stop SCREEN" })
        assertTrue(refused.isEmpty())
    }

    @Test
    fun `ayrilinca her sey kapanir`() = runTest {
        val engine = joined(CallAction.CreateOffer(1, "karsi"), CallAction.Start(Source.CAMERA))
        engine.roster(emptyList())
        runCurrent()
        engine.leave()
        engine.leave()
        runCurrent()
        assertTrue(engine.state.value.ended)
        assertNull(engine.state.value.reason)
        assertNull(engine.session)
        assertTrue(media.closed && media.links.single().closed)
        assertTrue("stop CAMERA" in media.calls)
        assertEquals(1, server.calls.count { it == "leave s1" })

        val before = cores.last().events.size
        engine.setCamera(true)
        advanceTimeBy(5_000)
        assertEquals(before, cores.last().events.size)
    }

    @Test
    fun `katilirken ayrilan sunucuda kalmaz`() = runTest {
        val gate = CompletableDeferred<JoinReply>()
        server.joins = { gate.await() }
        val engine = engine()
        engine.start()
        runCurrent()
        engine.leave()
        runCurrent()
        assertTrue(engine.state.value.ended)
        gate.complete(JoinReply.Joined(emptyList()))
        runCurrent()
        assertEquals(listOf("join s1", "leave s1"), server.calls)
    }

    @Test
    fun `dolu arama nedenini soyler`() = runTest {
        server.joins = { JoinReply.Refused("Arama dolu.") }
        val engine = engine()
        engine.start()
        runCurrent()
        assertTrue(engine.state.value.ended)
        assertEquals("Arama dolu.", engine.state.value.reason)
        assertTrue(media.closed)
    }

    @Test
    fun `ilk katilista ag yoksa beklenmez`() = runTest {
        server.joins = { JoinReply.Offline("Sunucuya ulaşılamadı.") }
        val engine = engine()
        engine.start()
        runCurrent()
        assertEquals("Sunucuya ulaşılamadı.", engine.state.value.reason)
    }

    @Test
    fun `dusen oturum yeni kimlikle ve sessizligi korunarak doner`() = runTest {
        val engine = joined(CallAction.CreateOffer(1, "karsi"), CallAction.Start(Source.CAMERA))
        engine.setMuted(true)
        runCurrent()
        var tries = 0
        server.joins = { if (++tries < 3) JoinReply.Offline("ağ yok") else JoinReply.Joined(emptyList()) }
        cores.last().answers.addLast(listOf(CallAction.Rejoin(true)))
        engine.roster(emptyList())
        runCurrent()
        assertTrue(engine.state.value.joining)
        assertFalse(engine.state.value.ended)
        assertTrue(media.links.single().closed)
        assertTrue("stop CAMERA" in media.calls)

        // Kapanan bağlantıdan geç gelen haber yeni oturuma karışmaz.
        media.links.single().onState(LinkState.CONNECTED)
        advanceTimeBy(7_000)
        assertFalse(engine.state.value.joining)
        assertEquals(2, cores.size)
        assertNotEquals(cores[0].session, cores[1].session)
        assertTrue(cores[1].muted && media.quiet)
        assertEquals("s2", engine.session)
        assertTrue(cores[1].events.none { it is CallEvent.Link })
    }

    @Test
    fun `hep cevrimdisi kalan arama sonunda kapanir`() = runTest {
        val engine = joined(CallAction.Rejoin(false))
        server.joins = { JoinReply.Offline("Sunucuya ulaşılamadı.") }
        engine.roster(emptyList())
        advanceTimeBy(5 * 60_000)
        assertTrue(engine.state.value.ended)
        assertEquals("Sunucuya ulaşılamadı.", engine.state.value.reason)
    }

    @Test
    fun `baska cihazdan girilen arama geri donmez`() = runTest {
        val engine = joined(CallAction.Replaced)
        engine.roster(emptyList())
        advanceTimeBy(60_000)
        assertTrue(engine.state.value.ended && media.closed)
        assertEquals("Aramaya başka bir cihazından girdin, burada kapandı.", engine.state.value.reason)
        assertEquals(1, cores.size)
    }

    @Test
    fun `biten birebir arama yeniden katilip karsiyi caldirmaz`() = runTest {
        val engine = joined(CallAction.HungUp)
        engine.settled()
        advanceTimeBy(60_000)
        assertEquals(1, cores.last().events.count { it == CallEvent.Settled })
        assertTrue(engine.state.value.ended && media.closed)
        assertEquals("Arama bitti.", engine.state.value.reason)
        assertEquals(1, server.calls.count { it.startsWith("join") })
    }

    @Test
    fun `telefon gorusmesi secilen sessizligi bozmaz`() = runTest {
        val engine = joined()
        engine.setHeld(true)
        runCurrent()
        assertTrue(media.quiet && media.deafened)
        assertEquals(CallEvent.SetMuted(true), last<CallEvent.SetMuted>())
        assertFalse(engine.state.value.muted)
        engine.setHeld(false)
        runCurrent()
        assertFalse(media.quiet || media.deafened)

        engine.setMuted(true)
        engine.setHeld(true)
        engine.setHeld(false)
        runCurrent()
        assertTrue(media.quiet)
        assertFalse(media.deafened)
    }

    @Test
    fun `eski oturuma gelen sinyal yok sayilir`() = runTest {
        val engine = joined()
        engine.signal("eski", "ali", "karsi", "{}")
        engine.signal("S1", "ali", "karsi", "{}")
        runCurrent()
        assertEquals(1, cores.last().events.count { it is CallEvent.Signal })
    }

    @Test
    fun `gonderilen kisi listesi cekirdege ulasir`() = runTest {
        val engine = joined()
        val people = listOf(Participant("u", "ali", "s9", muted = false, camera = false, screen = false))
        engine.roster(people)
        runCurrent()
        assertEquals(people, last<CallEvent.Roster>().participants)
    }
}
