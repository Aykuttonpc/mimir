package com.aykutcincik.mimir.realtime

import android.util.Log
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.data.AccessTokens
import com.aykutcincik.mimir.data.CallAnsweredEvent
import com.aykutcincik.mimir.data.CallHandledEvent
import com.aykutcincik.mimir.data.CallSimpleEvent
import com.aykutcincik.mimir.data.ConversationMemberAddedEvent
import com.aykutcincik.mimir.data.ConversationMemberRemovedEvent
import com.aykutcincik.mimir.data.ConversationReadEvent
import com.aykutcincik.mimir.data.ConversationRenamedEvent
import com.aykutcincik.mimir.data.FriendCodeRedeemedEvent
import com.aykutcincik.mimir.data.GroupKeysChangedEvent
import com.aykutcincik.mimir.data.IceCandidateEvent
import com.aykutcincik.mimir.data.IncomingCallEvent
import com.aykutcincik.mimir.data.MessageDeletedEvent
import com.aykutcincik.mimir.data.MessageDto
import com.aykutcincik.mimir.data.MessageEditedEvent
import com.aykutcincik.mimir.data.PresenceChangedEvent
import com.aykutcincik.mimir.data.TypingEvent
import com.microsoft.signalr.HubConnection
import com.microsoft.signalr.HubConnectionBuilder
import com.microsoft.signalr.HubConnectionState
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.withContext

/**
 * SignalR DM hub client (T-037). Android-only şu an (KMP refactor Sprint #6).
 * Auth: query string `?access_token=<jwt>` (backend Program.cs'te `OnMessageReceived` handler bunu alır).
 *
 * UX: ChatScreen lifecycle'ında start/stop; events → SharedFlow.
 * Java istemcisi kopunca kendiliğinden bağlanmaz; `keepConnected` yeniden bağlar.
 */
class RealtimeClient(
    private val accessToken: String,
    private val baseUrl: String = Apis.baseUrl,
) {
    @Volatile private var hub: HubConnection? = null
    @Volatile private var stopped = false
    private val closed = Channel<Unit>(Channel.CONFLATED)

    private val _events = MutableSharedFlow<RealtimeEvent>(replay = 0, extraBufferCapacity = 256)
    val events: SharedFlow<RealtimeEvent> = _events.asSharedFlow()

    sealed interface RealtimeEvent {
        data class Received(val msg: MessageDto) : RealtimeEvent
        data class Edited(val event: MessageEditedEvent) : RealtimeEvent
        data class Deleted(val event: MessageDeletedEvent) : RealtimeEvent
        data class Typing(val event: TypingEvent) : RealtimeEvent
        data class Presence(val event: PresenceChangedEvent) : RealtimeEvent
        // Sprint #14 — conversation events
        data class ConversationRead(val event: ConversationReadEvent) : RealtimeEvent
        data class MemberAdded(val event: ConversationMemberAddedEvent) : RealtimeEvent
        data class MemberRemoved(val event: ConversationMemberRemovedEvent) : RealtimeEvent
        data class Renamed(val event: ConversationRenamedEvent) : RealtimeEvent
        data class GroupKeysChanged(val event: GroupKeysChangedEvent) : RealtimeEvent
        /** Hesabın cihazları değişti. */
        data object DevicesChanged : RealtimeEvent
        data class FriendCodeRedeemed(val event: FriendCodeRedeemedEvent) : RealtimeEvent
        // Sprint #12 voice call signaling
        data class IncomingCall(val event: IncomingCallEvent) : RealtimeEvent
        data class CallAnswered(val event: CallAnsweredEvent) : RealtimeEvent
        data class IceCandidate(val event: IceCandidateEvent) : RealtimeEvent
        data class CallRejected(val event: CallSimpleEvent) : RealtimeEvent
        data class CallEnded(val event: CallSimpleEvent) : RealtimeEvent
        data class CallHandled(val event: CallHandledEvent) : RealtimeEvent
        /** Pomodoro odası ve grup araması; içeriğini odayı barındıran okur. */
        data class Room(val name: String, val json: String) : RealtimeEvent
        data object Connected : RealtimeEvent
        data object Disconnected : RealtimeEvent
        data class Error(val cause: Throwable) : RealtimeEvent
    }

    /** İptal edilene kadar bağlı tutar. [refreshToken] süresi dolan anahtarı yeniler. */
    suspend fun keepConnected(refreshToken: suspend () -> Unit) {
        var wait = MIN_BACKOFF_MS
        while (!stopped) {
            refreshToken()
            if (start()) {
                wait = MIN_BACKOFF_MS
                closed.receive()
            }
            delay(wait)
            wait = (wait * 2).coerceAtMost(MAX_BACKOFF_MS)
        }
    }

    suspend fun start(): Boolean = withContext(Dispatchers.IO) {
        if (hub?.connectionState == HubConnectionState.CONNECTED) return@withContext true

        val conn = try {
            val token = AccessTokens.latest ?: accessToken
            HubConnectionBuilder.create("${baseUrl.trimEnd('/')}/hubs/dm?access_token=$token").build()
        } catch (e: Exception) {
            Log.e(TAG, "Hub build failed", e)
            _events.tryEmit(RealtimeEvent.Error(e))
            return@withContext false
        }

        // Backend method names match (DmHub.cs)
        conn.on("MessageReceived", { dto ->
            _events.tryEmit(RealtimeEvent.Received(dto))
        }, MessageDto::class.java)

        conn.on("MessageEdited", { ev ->
            _events.tryEmit(RealtimeEvent.Edited(ev))
        }, MessageEditedEvent::class.java)

        conn.on("MessageDeleted", { ev ->
            _events.tryEmit(RealtimeEvent.Deleted(ev))
        }, MessageDeletedEvent::class.java)

        conn.on("Typing", { ev ->
            _events.tryEmit(RealtimeEvent.Typing(ev))
        }, TypingEvent::class.java)

        conn.on("PresenceChanged", { ev ->
            _events.tryEmit(RealtimeEvent.Presence(ev))
        }, PresenceChangedEvent::class.java)

        // Sprint #14 — conversation lifecycle events
        conn.on("ConversationRead", { ev ->
            _events.tryEmit(RealtimeEvent.ConversationRead(ev))
        }, ConversationReadEvent::class.java)

        conn.on("ConversationMemberAdded", { ev ->
            _events.tryEmit(RealtimeEvent.MemberAdded(ev))
        }, ConversationMemberAddedEvent::class.java)

        conn.on("ConversationMemberRemoved", { ev ->
            _events.tryEmit(RealtimeEvent.MemberRemoved(ev))
        }, ConversationMemberRemovedEvent::class.java)

        conn.on("GroupKeysChanged", { ev ->
            _events.tryEmit(RealtimeEvent.GroupKeysChanged(ev))
        }, GroupKeysChangedEvent::class.java)

        conn.on("DevicesChanged") { _events.tryEmit(RealtimeEvent.DevicesChanged) }

        conn.on("FriendCodeRedeemed", { ev ->
            _events.tryEmit(RealtimeEvent.FriendCodeRedeemed(ev))
        }, FriendCodeRedeemedEvent::class.java)

        conn.on("ConversationRenamed", { ev ->
            _events.tryEmit(RealtimeEvent.Renamed(ev))
        }, ConversationRenamedEvent::class.java)

        for (name in ROOM_EVENTS) {
            conn.on(name, { ev ->
                _events.tryEmit(RealtimeEvent.Room(name, org.json.JSONObject(ev).toString()))
            }, Map::class.java)
        }

        // Sprint #12 — call signaling events
        conn.on("IncomingCall", { ev ->
            _events.tryEmit(RealtimeEvent.IncomingCall(ev))
        }, IncomingCallEvent::class.java)

        conn.on("CallAnswered", { ev ->
            _events.tryEmit(RealtimeEvent.CallAnswered(ev))
        }, CallAnsweredEvent::class.java)

        conn.on("IceCandidate", { ev ->
            _events.tryEmit(RealtimeEvent.IceCandidate(ev))
        }, IceCandidateEvent::class.java)

        conn.on("CallRejected", { ev ->
            _events.tryEmit(RealtimeEvent.CallRejected(ev))
        }, CallSimpleEvent::class.java)

        conn.on("CallEnded", { ev ->
            _events.tryEmit(RealtimeEvent.CallEnded(ev))
        }, CallSimpleEvent::class.java)

        conn.on("CallHandled", { ev ->
            _events.tryEmit(RealtimeEvent.CallHandled(ev))
        }, CallHandledEvent::class.java)

        conn.onClosed { e ->
            Log.w(TAG, "Hub closed: ${e?.message}")
            _events.tryEmit(RealtimeEvent.Disconnected)
            closed.trySend(Unit)
        }

        closed.tryReceive()
        try {
            conn.start().blockingAwait()
            hub = conn
            if (stopped) {
                stop()
                return@withContext false
            }
            _events.tryEmit(RealtimeEvent.Connected)
            Log.i(TAG, "Hub connected")
            return@withContext true
        } catch (e: Exception) {
            Log.e(TAG, "Hub start failed", e)
            _events.tryEmit(RealtimeEvent.Error(e))
            return@withContext false
        }
    }

    suspend fun stop(): Unit = withContext(Dispatchers.IO) {
        stopped = true
        try { hub?.stop()?.blockingAwait() } catch (_: Exception) {}
        hub = null
    }

    // Dönüş değeri olmayan çağrı Completable'dır; beklenmezse hiç gönderilmez.
    private suspend fun call(method: String, vararg args: Any) = withContext(Dispatchers.IO) {
        val conn = hub?.takeIf { it.connectionState == HubConnectionState.CONNECTED }
            ?: throw IllegalStateException("Sunucuya bağlı değil")
        conn.invoke(method, *args).blockingAwait()
    }

    // Yalnızca görsel ipucu; ulaşmaması kullanıcıyı ilgilendirmez.
    private suspend fun tryCall(method: String, vararg args: Any) {
        try { call(method, *args) } catch (e: CancellationException) { throw e } catch (_: Exception) {}
    }

    suspend fun markConversationRead(conversationId: String) = tryCall("MarkConversationRead", conversationId)
    suspend fun sendTyping(conversationId: String, isTyping: Boolean) = tryCall("Typing", conversationId, isTyping)

    // Arama sinyali ulaşmazsa arayan bilmeli; hata yukarı atılır.
    suspend fun offerCall(toUserId: String, sealedOffer: String) = call("OfferCall", toUserId, sealedOffer)
    suspend fun answerCall(toUserId: String, sealedAnswer: String) = call("AnswerCall", toUserId, sealedAnswer)
    suspend fun sendIceCandidate(toUserId: String, sealedCandidate: String) =
        call("SendIceCandidate", toUserId, sealedCandidate)
    suspend fun rejectCall(toUserId: String) = call("RejectCall", toUserId)
    suspend fun endCall(toUserId: String) = call("EndCall", toUserId)

    val isConnected: Boolean
        get() = hub?.connectionState == HubConnectionState.CONNECTED

    companion object {
        val ROOM_EVENTS = listOf("PomodoroChanged", "PomodoroCheer", "RoomNotice", "GroupCallChanged", "GroupCallSignal")
        private const val TAG = "RealtimeClient"
        private const val MIN_BACKOFF_MS = 1_000L
        private const val MAX_BACKOFF_MS = 60_000L
    }
}
