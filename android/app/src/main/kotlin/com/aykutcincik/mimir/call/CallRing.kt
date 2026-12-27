package com.aykutcincik.mimir.call

import android.annotation.SuppressLint
import android.content.Context
import android.media.Ringtone
import android.media.RingtoneManager
import android.os.Build
import android.os.SystemClock
import android.util.Log
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.call.group.GroupCalls
import com.aykutcincik.mimir.call.group.callState
import com.aykutcincik.mimir.crypto.MessageBox
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.RoomApi
import com.aykutcincik.mimir.data.SavedAuth
import com.aykutcincik.mimir.data.TokenKeeper
import com.aykutcincik.mimir.push.Notifications
import com.aykutcincik.mimir.ui.call.Pip
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.json.JSONTokener

/** Gelen birebir aramalar: çalar, açılır, reddedilir. Arama açılınca gerisini GroupCalls yürütür. */
@SuppressLint("StaticFieldLeak") // Yalnızca uygulama bağlamı tutulur.
object CallRing {
    private const val TAG = "MimirCall"
    private const val ASK_EVERY_MS = 4_000L
    private const val REASON_WAIT_MS = 2_000L
    private const val AWAY_MS = 700L

    // Defter tek iş parçacığı bekler.
    @OptIn(ExperimentalCoroutinesApi::class)
    private val line = Dispatchers.Default.limitedParallelism(1)
    private val scope = CoroutineScope(SupervisorJob() + line)
    private val book = RingBook(SystemClock::elapsedRealtime)

    private val _calls = MutableStateFlow<List<RingingCall>>(emptyList())
    val calls: StateFlow<List<RingingCall>> = _calls

    private val _answered = MutableStateFlow<String?>(null)
    /** Bildirimden açılan aramanın sohbeti; ekran kurulunca katılır. */
    val answered: StateFlow<String?> = _answered

    private var app: Context? = null
    private var userId = ""
    private var token = ""
    @Volatile private var api: RoomApi? = null
    private var asking: Job? = null
    private var tone: Ringtone? = null

    @Synchronized
    fun bind(ctx: Context, accessToken: String, userId: String) {
        if (this.userId.isNotEmpty() && this.userId != userId) silence()
        if (api == null || token != accessToken || this.userId != userId) api = Apis.room(accessToken)
        token = accessToken
        this.userId = userId
        if (app != null) return
        val context = ctx.applicationContext
        app = context
        scope.launch(Dispatchers.Main) { announce(context) }
    }

    @Synchronized
    fun signOut() {
        silence()
        api = null
        userId = ""
        token = ""
    }

    private fun silence() {
        _answered.value = null
        scope.launch {
            book.calls.forEach { book.close(it.conversationId) }
            publish()
        }
    }

    /** Bildirimle uyanınca çağrılır; süreç durdurulmasın diye zil susana dek döner. */
    suspend fun wake(ctx: Context, saved: SavedAuth) {
        bind(ctx, saved.accessToken, saved.userId)
        ask()
        calls.first { it.isEmpty() }
    }

    /** Kopukken başlayan arama çalsın, biten sussun. */
    fun online() { scope.launch { ask() } }

    fun event(name: String, json: String) {
        if (name != "CallRinging" && name != "CallSettled") return
        val value = runCatching { JSONTokener(json).nextValue() as? JSONObject }.getOrNull() ?: return
        scope.launch {
            if (name == "CallRinging") {
                ringingCall(value)?.let(book::add)
                publish()
            } else {
                settle(value.optString("conversationId"), value.optString("reason"))
            }
        }
    }

    /** Arama açılıyor; zil susar. */
    fun take(call: RingingCall) = close(call.conversationId)

    /** Bildirimden de çağrılır; uygulama o sırada yeni uyanmış olabilir. */
    suspend fun decline(ctx: Context, conversationId: String) {
        close(conversationId)
        val client = api ?: (TokenKeeper.current(ctx) as? ApiResult.Success)?.value?.let {
            bind(ctx, it.accessToken, it.userId)
            api
        }
        val reply = client?.send("POST", "api/groups/$conversationId/call/decline")
        if (reply !is ApiResult.Success) Log.w(TAG, "arama reddi sunucuya ulaşmadı")
    }

    fun decline(ctx: Context, call: RingingCall) { scope.launch { decline(ctx, call.conversationId) } }

    fun answerFromNotification(conversationId: String) { _answered.value = conversationId }

    /** Bildirimden açılan arama hâlâ çalıyorsa onu verir. */
    suspend fun find(conversationId: String): RingingCall? = withContext(line) {
        fun known() = book.calls.firstOrNull { it.conversationId.equals(conversationId, ignoreCase = true) }
        known() ?: run {
            ask()
            known()
        }
    }

    fun answerHandled() { _answered.value = null }

    private fun close(conversationId: String) {
        scope.launch {
            book.close(conversationId)
            publish()
        }
    }

    private suspend fun ask() = withContext(line) {
        val reply = api?.send("GET", "api/call/ringing") as? ApiResult.Success ?: return@withContext
        val gone = book.list(ringingCalls(reply.value) ?: return@withContext)
        publish()
        gone.forEach { scope.launch { explain(it) } }
    }

    private fun publish() {
        _calls.value = book.calls
        if (book.calls.isEmpty() || asking?.isActive == true) return
        // Canlı bağlantı arkada kopuk olabilir; arayan vazgeçince zil yine de susmalı.
        asking = scope.launch {
            while (book.calls.isNotEmpty()) {
                delay(ASK_EVERY_MS)
                ask()
                book.expire().forEach(::missed)
                _calls.value = book.calls
            }
        }
    }

    private fun settle(conversationId: String, reason: String) {
        val rung = book.close(conversationId)
        publish()
        if (rung != null) {
            if (reason == "missed" || reason == "cancelled") missed(rung)
            return
        }
        GroupCalls.settled(conversationId, reason)
    }

    /** Neden bildirilmediyse öteki cihazda açılıp açılmadığına bakılır. */
    private suspend fun explain(call: RingingCall) {
        delay(REASON_WAIT_MS)
        if (!book.unexplained(call)) return
        val reply = api?.send("GET", "api/groups/${call.conversationId}/call")
        val people = (reply as? ApiResult.Success)?.let { runCatching { callState(it.value) }.getOrNull() }.orEmpty()
        if (people.isEmpty()) missed(call)
    }

    private fun missed(call: RingingCall) {
        val ctx = app ?: return
        if (MessageBox.foreground.value) GroupCalls.notice("Cevapsız arama: ${call.caller}")
        else Notifications.showMissedCall(ctx, call)
    }

    /** Uygulama ekrandayken kendi sesiyle, değilken bildirimle çalar; ikisi üst üste binmez. */
    private suspend fun announce(ctx: Context) {
        combine(calls, MessageBox.foreground) { list, foreground -> list.firstOrNull() to foreground }.collectLatest { (call, foreground) ->
            ring(ctx, call != null && foreground && GroupCalls.state.value == null)
            if (call == null || foreground) {
                Notifications.cancelIncomingCall(ctx)
                return@collectLatest
            }
            // Bildirim ekranı açarken uygulama bir an arkada sayılır; yeniden bildirmek döngüye girerdi.
            delay(AWAY_MS)
            if (!Pip.asking) Notifications.showIncomingCall(ctx, call)
        }
    }

    private fun ring(ctx: Context, on: Boolean) {
        if (!on) {
            tone?.stop()
            tone = null
            return
        }
        if (tone != null) return
        tone = runCatching {
            RingtoneManager.getRingtone(ctx, RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE))?.apply {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) isLooping = true
                play()
            }
        }.getOrNull()
    }
}
