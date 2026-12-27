package com.aykutcincik.mimir.call.group

import com.aykutcincik.mimir.crypto.ffi.CallAction
import com.aykutcincik.mimir.crypto.ffi.CallCoreInterface
import com.aykutcincik.mimir.crypto.ffi.CallEvent
import com.aykutcincik.mimir.crypto.ffi.CallView
import com.aykutcincik.mimir.crypto.ffi.LinkState
import com.aykutcincik.mimir.crypto.ffi.Participant
import com.aykutcincik.mimir.crypto.ffi.SendOutcome
import com.aykutcincik.mimir.crypto.ffi.SendPlan
import com.aykutcincik.mimir.crypto.ffi.Showing
import com.aykutcincik.mimir.crypto.ffi.SignalKind
import com.aykutcincik.mimir.crypto.ffi.Source
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import org.webrtc.VideoTrack
import java.util.UUID

sealed interface JoinReply {
    data class Joined(val participants: List<Participant>) : JoinReply
    data class Refused(val message: String) : JoinReply
    /** Geçici sorun; süren aramaya dönülüyorsa yeniden denenir. */
    data class Offline(val message: String) : JoinReply
}

sealed interface BeatReply {
    data class Alive(val participants: List<Participant>) : BeatReply
    data class Refused(val code: String) : BeatReply
    data object Gone : BeatReply
    data object Failed : BeatReply
}

/** Aramanın sunucusu. Sinyaller burada mühürlenir. */
interface GroupCallServer {
    suspend fun join(session: String): JoinReply
    suspend fun beat(session: String, muted: Boolean, camera: Boolean, screen: Boolean): BeatReply
    suspend fun leave(session: String)
    suspend fun send(session: String, toUser: String, toSession: String, kind: SignalKind, body: String): SendOutcome
}

class LinkVideo(val camera: VideoTrack?, val screen: VideoTrack?)

/** Tek kişiyle kurulan bağlantı. */
interface MediaLink {
    /** Karşının görüntü kanalları; açıklamalar yerleşmeden boştur. */
    val video: LinkVideo?
    suspend fun offer(): String
    suspend fun answer(sdp: String): String
    suspend fun accept(sdp: String)
    fun send(plan: SendPlan)
    /** Karşının anlık ses düzeyi, 0..1. */
    suspend fun level(): Double
    fun close()
}

/** Mikrofon, kamera, ekran ve bağlantılar. */
interface GroupMedia {
    fun link(onState: (LinkState) -> Unit): MediaLink
    /** Yakalama başlamadıysa `false`. */
    suspend fun start(source: Source): Boolean
    fun stop(source: Source)
    fun setMuted(muted: Boolean)
    /** Telefon görüşmesi sırasında ötekilerin sesi de kesilir. */
    fun setDeaf(deaf: Boolean)
    suspend fun ownLevel(): Double
    fun close()
}

/**
 * Bir grup aramasını ya da birebir aramayı yürütür: kuralları ortak çekirdek (CallCore) verir, burası uygular.
 * Bütün durum tek iş parçacığında değişir; [scope] sıralı bir dağıtıcı taşımalıdır.
 */
class GroupCallEngine(
    private val server: GroupCallServer,
    private val media: GroupMedia,
    private val newCore: (session: String, muted: Boolean) -> CallCoreInterface,
    private val scope: CoroutineScope,
    private val now: () -> Long,
    private val newSession: () -> String = { UUID.randomUUID().toString() },
) {
    data class State(
        val joining: Boolean = true,
        val ended: Boolean = false,
        /** Kullanıcı kendisi ayrılmadıysa aramanın neden bittiği. */
        val reason: String? = null,
        val muted: Boolean = false,
        val held: Boolean = false,
        val view: CallView? = null,
        val videos: Map<String, LinkVideo> = emptyMap(),
        /** Konuşan oturumlar; kendimiz [ME]. */
        val speaking: Set<String> = emptySet(),
    )

    private val _state = MutableStateFlow(State())
    val state: StateFlow<State> = _state

    /** Kamera ya da ekran kullanıcı istemeden kapandı ya da hiç açılamadı. */
    var onRefused: (Source, code: String) -> Unit = { _, _ -> }

    private var round: Round? = null
    private var showing = Showing.FULL
    private var pinned: String? = null

    /** Konuşanı gösteren bir ekran açık mı; değilse ses düzeyi boşuna ölçülmez. */
    @Volatile var listening = true

    /** Sinyal çözen taraf, zarfın bize ait olduğunu bununla denetler. */
    @Volatile var session: String? = null
        private set

    fun start(muted: Boolean = false) {
        scope.launch {
            _state.value = _state.value.copy(muted = muted)
            enter(again = false)
        }
    }

    fun leave() {
        scope.launch { finish(null) }
    }

    fun setMuted(muted: Boolean) = scope.launch {
        _state.value = _state.value.copy(muted = muted)
        applyMute()
    }

    /** Telefon görüşmesi araya girince ses iki yönde de durur; seçilen sessizlik durumu bozulmaz. */
    fun setHeld(held: Boolean) = scope.launch {
        if (_state.value.held == held) return@launch
        _state.value = _state.value.copy(held = held)
        media.setDeaf(held)
        applyMute()
    }

    fun setCamera(on: Boolean) = post(CallEvent.SetCamera(on))
    fun setScreen(on: Boolean) = post(CallEvent.SetScreen(on))
    fun networkChanged() = post(CallEvent.NetworkChanged)
    /** Birebir aramanın bittiği bildirildi; çekirdek sunucuya sorup doğrular. */
    fun settled() = post(CallEvent.Settled)
    fun roster(participants: List<Participant>) = post(CallEvent.Roster(participants))

    fun signal(toSession: String, fromUser: String, fromSession: String, body: String) = scope.launch {
        val current = round ?: return@launch
        if (current.session.equals(toSession, ignoreCase = true)) current.handle(CallEvent.Signal(fromUser, fromSession, body))
    }

    fun show(showing: Showing, pinned: String?) = scope.launch {
        this@GroupCallEngine.showing = showing
        this@GroupCallEngine.pinned = pinned
        round?.handle(CallEvent.SetShowing(showing, pinned))
    }

    private fun post(event: CallEvent) = scope.launch { round?.handle(event) }

    private fun applyMute() {
        val quiet = _state.value.run { muted || held }
        media.setMuted(quiet)
        round?.handle(CallEvent.SetMuted(quiet))
    }

    private suspend fun enter(again: Boolean) {
        val quiet = _state.value.run { muted || held }
        val mine = Round(newSession(), quiet)
        round = mine
        session = mine.session
        media.setMuted(quiet)
        _state.value = _state.value.copy(joining = true, view = null, videos = emptyMap(), speaking = emptySet())
        mine.handle(CallEvent.SetShowing(showing, pinned))
        var tries = 0
        while (true) {
            val reply = server.join(mine.session)
            if (round !== mine) {
                // İstek yoldayken ayrıldık: sunucuda boş bir katılımcı kalmasın.
                if (reply !is JoinReply.Refused) server.leave(mine.session)
                return
            }
            when (reply) {
                is JoinReply.Joined -> {
                    mine.joined(reply.participants)
                    return
                }
                is JoinReply.Refused -> return finish(reply.message)
                is JoinReply.Offline -> {
                    if (!again || ++tries >= REJOIN_TRIES) return finish(reply.message)
                    delay(REJOIN_WAIT_MS)
                    if (round !== mine) return
                }
            }
        }
    }

    private fun finish(reason: String?) {
        val last = round
        if (_state.value.ended) return
        round = null
        session = null
        last?.close()
        media.close()
        _state.value = _state.value.copy(
            joining = false, ended = true, reason = reason, view = null, videos = emptyMap(), speaking = emptySet(),
        )
        if (last != null && last.live) scope.launch { server.leave(last.session) }
    }

    /** Sunucudaki tek oturum. Oturum düşünce yenisi kurulur; eskisinden geç gelen sonuçlar yok sayılır. */
    private inner class Round(val session: String, muted: Boolean) {
        private val core = newCore(session, muted)
        private val links = HashMap<Long, MediaLink>()
        private val wanted = HashSet<Source>()
        private val work = CoroutineScope(scope.coroutineContext + SupervisorJob(scope.coroutineContext[Job]))
        var live = false
            private set

        fun joined(participants: List<Participant>) {
            live = true
            _state.value = _state.value.copy(joining = false, view = core.view())
            handle(CallEvent.Joined(participants))
            work.launch {
                while (true) {
                    delay(TICK_MS)
                    handle(CallEvent.Tick)
                }
            }
            work.launch {
                while (true) {
                    delay(LEVEL_MS)
                    if (listening) listen()
                }
            }
        }

        fun handle(event: CallEvent) {
            if (round !== this) return
            for (action in core.handle(event, now())) perform(action)
        }

        fun close() {
            work.cancel()
            links.values.forEach { it.close() }
            links.clear()
            wanted.toList().forEach(::stop)
            (core as? AutoCloseable)?.close()
        }

        private fun perform(action: CallAction) {
            when (action) {
                is CallAction.CreateOffer -> describe(action.link) { it.offer() }
                is CallAction.CreateAnswer -> describe(action.link) { it.answer(action.sdp) }
                is CallAction.ApplyAnswer -> links[action.link]?.let { link ->
                    work.launch {
                        if (attempt { link.accept(action.sdp) } == null) handle(CallEvent.Link(action.link, LinkState.FAILED))
                        else publish()
                    }
                }
                is CallAction.CloseLink -> links.remove(action.link)?.close()
                is CallAction.Send -> work.launch {
                    val outcome = attempt { server.send(session, action.toUser, action.toSession, action.kind, action.body) }
                    handle(CallEvent.SendDone(action.ticket, outcome ?: SendOutcome.FAILED))
                }
                is CallAction.Beat -> work.launch {
                    val reply = attempt { server.beat(session, action.muted, action.camera, action.screen) }
                    handle(
                        when (reply) {
                            is BeatReply.Alive -> CallEvent.BeatOk(action.ticket, reply.participants)
                            is BeatReply.Refused -> CallEvent.BeatRefused(action.ticket, reply.code)
                            BeatReply.Gone -> CallEvent.BeatGone(action.ticket)
                            BeatReply.Failed, null -> CallEvent.BeatFailed(action.ticket)
                        },
                    )
                }
                is CallAction.Start -> start(action.source)
                is CallAction.Stop -> stop(action.source)
                is CallAction.Refused -> onRefused(action.source, action.code)
                is CallAction.Rejoin -> {
                    live = false
                    round = null
                    close()
                    scope.launch { if (!_state.value.ended && round == null) enter(again = true) }
                }
                CallAction.Replaced -> finish("Aramaya başka bir cihazından girdin, burada kapandı.")
                CallAction.HungUp -> finish("Arama bitti.")
                CallAction.End -> finish("Bağlantı uzun süre gelmedi, arama kapandı.")
                CallAction.Changed -> publish()
            }
        }

        private fun describe(id: Long, make: suspend (MediaLink) -> String) {
            val link = media.link { state -> scope.launch { if (links.containsKey(id)) handle(CallEvent.Link(id, state)) } }
            links[id] = link
            work.launch {
                val sdp = attempt { make(link) }
                if (links[id] !== link) return@launch
                handle(if (sdp != null) CallEvent.LocalSdp(id, sdp) else CallEvent.LocalSdpFailed(id))
                publish()
            }
        }

        private fun start(source: Source) {
            wanted += source
            work.launch {
                val started = attempt { media.start(source) } == true
                when {
                    // Başlarken vazgeçildiyse yakalama açık kalmasın.
                    source !in wanted -> media.stop(source)
                    !started -> {
                        handle(off(source))
                        onRefused(source, "failed")
                    }
                    // Hatlar, kaynağın kanalı oluşunca bağlanır.
                    else -> publish()
                }
            }
        }

        private fun stop(source: Source) {
            wanted -= source
            media.stop(source)
            publish()
        }

        private fun publish() {
            if (round !== this || !live) return
            val view = core.view()
            for (plan in core.plan()) links[plan.link]?.send(plan)
            val videos = view.peers.mapNotNull { peer -> links[peer.link ?: return@mapNotNull null]?.video?.let { peer.session to it } }.toMap()
            _state.value = _state.value.copy(view = view, videos = videos)
        }

        private suspend fun listen() {
            val view = _state.value.view ?: return
            val loud = HashSet<String>()
            if (!view.muted && media.ownLevel() > SPEAKING) loud += ME
            for (peer in view.peers) {
                if (!peer.muted && (links[peer.link ?: continue]?.level() ?: 0.0) > SPEAKING) loud += peer.session
            }
            if (round === this && loud != _state.value.speaking) _state.value = _state.value.copy(speaking = loud)
        }
    }

    private suspend fun <T> attempt(work: suspend () -> T): T? = try {
        work()
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        null
    }

    companion object {
        const val ME = "ben"
        private const val TICK_MS = 400L
        private const val LEVEL_MS = 500L
        private const val SPEAKING = 0.02
        private const val REJOIN_WAIT_MS = 3_000L
        private const val REJOIN_TRIES = 30

        private fun off(source: Source) = if (source == Source.CAMERA) CallEvent.SetCamera(false) else CallEvent.SetScreen(false)
    }
}
