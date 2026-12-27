package com.aykutcincik.mimir.call.group

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.SystemClock
import android.util.Log
import androidx.core.content.ContextCompat
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.call.CallDevices
import com.aykutcincik.mimir.call.CallService
import com.aykutcincik.mimir.call.media.CameraFeed
import com.aykutcincik.mimir.call.media.ScreenFeed
import com.aykutcincik.mimir.call.settledText
import com.aykutcincik.mimir.call.turnServers
import com.aykutcincik.mimir.crypto.E2ee
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.crypto.ffi.CallCore
import com.aykutcincik.mimir.crypto.ffi.Participant
import com.aykutcincik.mimir.crypto.ffi.Showing
import com.aykutcincik.mimir.crypto.ffi.Source
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.RoomApi
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.json.JSONTokener
import org.webrtc.PeerConnection

fun refusalText(source: Source, code: String): String = when {
    code == "camera_full" -> "Aynı anda en fazla 4 kamera açılabilir."
    code == "screen_busy" -> "Şu anda başka biri ekranını paylaşıyor."
    source == Source.CAMERA -> "Kamera açılamadı."
    else -> "Ekran paylaşımı başlatılamadı."
}

/** Grup aramalarının ve birebir aramaların uygulamadaki tek girişi. Ekrandan bağımsızdır: ekran kapansa da arama sürer. */
@SuppressLint("StaticFieldLeak") // Yalnızca uygulama bağlamı tutulur.
object GroupCalls {
    data class Active(
        val conversationId: String,
        val title: String,
        /** İki kişilik arama; karşıdaki çıkınca biter. */
        val direct: Boolean,
        val call: GroupCallEngine.State,
        val camera: CameraFeed,
    )

    private class Running(
        val conversationId: String,
        val title: String,
        val direct: Boolean,
        val engine: GroupCallEngine,
        val camera: CameraFeed,
        val screen: ScreenFeed,
    ) {
        /** Aramanın neden bittiği kullanıcıya söylendi. */
        @Volatile var told = false
    }

    private const val TAG = "MimirCall"
    private const val TURN_FRESH_MS = 5 * 60_000L

    // Çekirdek tek iş parçacığı bekler; bütün arama durumu bu sırada değişir.
    @OptIn(ExperimentalCoroutinesApi::class)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default.limitedParallelism(1))

    private val _state = MutableStateFlow<Active?>(null)
    val state: StateFlow<Active?> = _state

    private val _notices = MutableSharedFlow<String>(extraBufferCapacity = 8)
    /** Kullanıcıya bir kez gösterilecek kısa bilgiler. */
    val notices: SharedFlow<String> = _notices

    private val _rosters = MutableStateFlow<Map<String, List<Participant>>>(emptyMap())
    /** Sohbetlere göre aramadakiler; katılmadan önce de gösterilir. */
    val rosters: StateFlow<Map<String, List<Participant>>> = _rosters

    private var app: Context? = null
    private var userId = ""
    private var token = ""
    @Volatile private var api: RoomApi? = null
    @Volatile private var running: Running? = null
    @Volatile private var onScreen = false
    @Volatile private var roomOpen = false
    private var turn: Pair<Long, List<PeerConnection.IceServer>>? = null

    fun bind(ctx: Context, accessToken: String, userId: String) {
        if (this.userId != userId) leave()
        app = ctx.applicationContext
        this.userId = userId
        token = accessToken
        api = Apis.room(accessToken)
        scope.launch { turn = null }
    }

    fun signOut() {
        leave()
        api = null
        userId = ""
        _rosters.value = emptyMap()
    }

    fun join(conversationId: String, title: String, direct: Boolean = false) {
        scope.launch {
            val ctx = app ?: return@launch
            val client = api ?: return@launch
            if (running?.conversationId == conversationId) return@launch
            if (ContextCompat.checkSelfPermission(ctx, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
                notice("Aramaya katılmak için mikrofon izni gerekiyor.")
                return@launch
            }
            running?.engine?.leave()
            begin(ctx, client, conversationId, title, direct)
        }
    }

    private fun begin(ctx: Context, client: RoomApi, conversationId: String, title: String, direct: Boolean) {
        val factory = CallDevices.factory(ctx)
        val audio = CallDevices.audio(ctx)
        val camera = CameraFeed(ctx, factory, 640, 360, 20) {
            setCamera(false)
            notice("Kamera kapandı: başka bir uygulama kullanıyor olabilir.")
        }
        val screen = ScreenFeed(ctx, factory, { withContext(Dispatchers.Main) { CallService.allowScreen(ctx) } }) {
            setScreen(false)
        }
        val engine = GroupCallEngine(
            server = MimirCallServer(client, conversationId),
            media = PeerMedia(factory, ::servers, camera, screen),
            newCore = { session, muted -> CallCore(session, true, muted) },
            scope = scope,
            now = SystemClock::elapsedRealtime,
        )
        val mine = Running(conversationId, title, direct, engine, camera, screen)
        engine.onRefused = { source, code ->
            if (source == Source.SCREEN) {
                screen.permission = null
                scope.launch(Dispatchers.Main) { CallService.forgetScreen() }
            }
            notice(refusalText(source, code))
        }
        engine.listening = onScreen || roomOpen
        running = mine
        // Ses odağı ve arama modu, mikrofon açılmadan önce alınmalı.
        audio.start(mine)
        engine.setHeld(audio.held.value)
        engine.start()
        scope.launch {
            val last = engine.state
                .onEach { if (running === mine && !it.ended) _state.value = Active(conversationId, title, direct, it, camera) }
                .first { it.ended }
            audio.stop(mine)
            if (running === mine) {
                running = null
                _state.value = null
            }
            last.reason?.takeUnless { mine.told }?.let(::notice)
        }
    }

    fun leave() {
        val left = running ?: return
        left.engine.leave()
    }

    fun setMuted(muted: Boolean) { running?.engine?.setMuted(muted) }
    fun setHeld(held: Boolean) { running?.engine?.setHeld(held) }
    fun setCamera(on: Boolean) { running?.engine?.setCamera(on) }
    fun switchCamera() { running?.camera?.switch() }
    fun setScreen(on: Boolean) { running?.engine?.setScreen(on) }

    /** Sistemin ekran paylaşma penceresinde verilen izinle paylaşıma başlar. */
    fun shareScreen(permission: Intent) {
        val now = running ?: return
        now.screen.permission = permission
        now.engine.setScreen(true)
    }

    /** Sunucu birebir aramanın yanıtlandığını ya da bittiğini bildirdi. */
    fun settled(conversationId: String, reason: String) {
        val now = running?.takeIf { it.conversationId.equals(conversationId, ignoreCase = true) } ?: return
        if (reason == "answered") return
        settledText(reason, now.title)?.let {
            now.told = true
            notice(it)
        }
        now.engine.settled()
    }

    fun networkChanged() { running?.engine?.networkChanged() }

    fun show(showing: Showing, pinned: String?) {
        val engine = running?.engine ?: return
        onScreen = showing != Showing.HIDDEN
        engine.listening = onScreen || roomOpen
        engine.show(showing, pinned)
    }

    /** Oda sayfası da konuşanı gösterir; arama ekranı kapalıyken ses düzeyi onun için ölçülür. */
    fun listen(room: Boolean) {
        roomOpen = room
        running?.engine?.listening = onScreen || roomOpen
    }

    fun notice(text: String) { _notices.tryEmit(text) }

    // ───── Sunucu ─────

    fun refresh(conversationId: String) {
        val client = api ?: return
        scope.launch {
            val reply = client.send("GET", "api/groups/$conversationId/call") as? ApiResult.Success ?: return@launch
            changed(conversationId, runCatching { callState(reply.value) }.getOrNull() ?: return@launch)
        }
    }

    /** Bağlantı koptuğu sırada giren çıkanlar bildirilmez; durum yeniden okunur. */
    fun online() {
        val shown = _rosters.value.keys + listOfNotNull(running?.conversationId)
        shown.forEach(::refresh)
    }

    suspend fun event(name: String, json: String) {
        if (name != "GroupCallChanged" && name != "GroupCallSignal") return
        val value = runCatching { JSONTokener(json).nextValue() as? JSONObject }.getOrNull() ?: return
        if (name == "GroupCallChanged") changed(value.optString("conversationId"), GroupCallWire.participants(value)) else signal(value)
    }

    private fun changed(conversationId: String, participants: List<Participant>) {
        _rosters.update { it + (conversationId to participants) }
        running?.takeIf { it.conversationId.equals(conversationId, ignoreCase = true) }?.engine?.roster(participants)
    }

    private suspend fun signal(event: JSONObject) {
        val now = running ?: return
        val to = event.optString("toSessionId")
        if (!to.equals(now.engine.session, ignoreCase = true)) return
        val item = try {
            E2ee.openCall(event.optString("fromUserId"), event.optString("payload"))
        } catch (e: E2eeException) {
            Log.w(TAG, "arama sinyali açılamadı: ${e.message}")
            null
        } ?: return
        val signal = GroupCallWire.unwrap(event, item.kind, item.conversationId, item.body) ?: return
        val member = try {
            E2ee.mayCall(item.conversationId, signal.fromUser)
        } catch (e: E2eeException) {
            false
        }
        if (!member) return
        now.engine.signal(signal.toSession, signal.fromUser, signal.fromSession, signal.body)
    }

    // Her kişi için ayrı sorulmaz; alınamadıysa sonraki bağlantı yeniden dener.
    private suspend fun servers(): List<PeerConnection.IceServer> {
        val now = SystemClock.elapsedRealtime()
        turn?.let { (at, list) -> if (now - at < TURN_FRESH_MS) return list }
        return turnServers(token).also { if (it.isNotEmpty()) turn = now to it }
    }
}
