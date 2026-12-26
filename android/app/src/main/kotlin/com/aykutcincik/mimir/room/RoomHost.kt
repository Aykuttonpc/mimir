package com.aykutcincik.mimir.room

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.MutableContextWrapper
import android.content.pm.PackageManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.core.content.ContextCompat
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.crypto.E2ee
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.crypto.MessageBox
import com.aykutcincik.mimir.crypto.NeedsApprovalException
import com.aykutcincik.mimir.crypto.ffi.ItemKind
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.RoomApi
import com.aykutcincik.mimir.push.Notifications
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import org.json.JSONObject
import org.json.JSONTokener
import java.io.ByteArrayInputStream

/**
 * Pomodoro odası ve grup aramasını çizen sayfayı barındırır. Tek ve kalıcıdır:
 * ekrandan çıkınca ya da uygulama arkaya geçince arama sürsün diye.
 */
@SuppressLint("StaticFieldLeak") // Ekran ayrılınca bağlam uygulamanınkine döner (detach).
object RoomHost {
    data class Voice(val active: Boolean = false, val muted: Boolean = false, val conversationId: String = "", val title: String = "")
    data class Room(val id: String, val title: String, val pomodoro: Boolean, val dark: Boolean)

    private const val TAG = "MimirRoom"
    private const val ORIGIN = "https://appassets.androidplatform.net/"
    private val FILES = mapOf(
        "room.html" to "text/html", "style.css" to "text/css", "room.css" to "text/css",
        "dom.js" to "text/javascript", "call.js" to "text/javascript", "room.js" to "text/javascript", "levels.js" to "text/javascript",
        "phone.js" to "text/javascript",
    )
    private val PICTURE = Regex("odul/[a-z-]+\\.webp")

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val main = Handler(Looper.getMainLooper())
    private val _voice = MutableStateFlow(Voice())
    val voice: StateFlow<Voice> = _voice

    /** Odadaki ekran verir: mikrofon iznini sorar, yanıtı geri çağırır. */
    var askMicrophone: ((answer: (Boolean) -> Unit) -> Unit)? = null

    private var app: Context? = null
    private var userId = ""
    @Volatile private var api: RoomApi? = null
    @Volatile private var session: String? = null

    // Yalnızca ana iş parçacığında dokunulur.
    private var web: WebView? = null
    private var holder: MutableContextWrapper? = null
    private var ready = false
    private var room: Room? = null
    private val queue = ArrayDeque<String>()
    private var sound: CallSound? = null

    fun bind(ctx: Context, accessToken: String, userId: String) {
        app = ctx.applicationContext
        if (this.userId != userId) {
            shutdown()
            this.userId = userId
        }
        api = Apis.room(accessToken)
    }

    /** Çıkışta: arama kapanır, sayfa silinir. */
    fun signOut() {
        val old = api
        val left = _voice.value.conversationId.takeIf { _voice.value.active }
        val mine = session
        main.post { shutdown(); userId = "" }
        if (old != null && left != null && mine != null) {
            scope.launch { old.send("DELETE", "api/groups/$left/call/$mine") }
        }
    }

    private fun shutdown() {
        session = null
        ready = false
        room = null
        queue.clear()
        web?.let { (it.parent as? ViewGroup)?.removeView(it); it.destroy() }
        web = null
        holder = null
        follow(Voice())
    }

    // ───── Ekran ─────

    fun attach(ctx: Context, open: Room): WebView {
        val view = ensure()
        (view.parent as? ViewGroup)?.removeView(view)
        // Tarih seçici gibi pencereler etkinliğin bağlamını ister.
        holder?.baseContext = ctx
        room = open
        if (ready) show(open)
        return view
    }

    fun detach(id: String) {
        if (room?.id != id) return
        web?.let { (it.parent as? ViewGroup)?.removeView(it) }
        app?.let { holder?.baseContext = it }
        room = null
        run("Phone.close()")
    }

    fun leaveCall() {
        main.post { if (ready) run("Phone.leaveCall()") }
    }

    private fun show(open: Room) {
        val chat = JSONObject()
            .put("me", JSONObject().put("id", userId))
            .put("id", open.id).put("title", open.title).put("pomodoro", open.pomodoro).put("dark", open.dark)
        run("Phone.open(${js(chat)})")
    }

    // JSON'da geçerli olan satır ayırıcılar eski sayfa motorlarında betiği bozar.
    private fun js(value: Any?): String = value.toString().replace("\u2028", "\\u2028").replace("\u2029", "\\u2029")

    private fun run(script: String) {
        if (ready) web?.evaluateJavascript(script, null)
    }

    private fun push(payload: JSONObject) {
        val script = "Phone.push(${js(payload)})"
        main.post {
            when {
                ready -> run(script)
                web != null -> queue.addLast(script)
            }
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun ensure(): WebView {
        web?.let { return it }
        val context = MutableContextWrapper(app!!)
        holder = context
        return WebView(context).also { view ->
            web = view
            view.layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
            view.setBackgroundColor(android.graphics.Color.TRANSPARENT)
            with(view.settings) {
                javaScriptEnabled = true
                domStorageEnabled = true
                mediaPlaybackRequiresUserGesture = false
                allowFileAccess = false
                allowContentAccess = false
            }
            // Arka planda süreç öldürülürse arama düşer.
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                view.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, false)
            }
            view.webViewClient = Pages
            view.webChromeClient = Chrome
            view.addJavascriptInterface(Bridge, "MimirNative")
            view.loadUrl(ORIGIN + "room.html")
        }
    }

    private object Pages : WebViewClient() {
        // Sayfa yalnızca paketteki dosyalardan oluşur; ağa kendisi çıkamaz.
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
            val name = request.url.toString().removePrefix(ORIGIN)
            val type = FILES[name] ?: "image/webp".takeIf { PICTURE.matches(name) }
            val body = if (type == null) null else runCatching { app!!.assets.open("room/$name") }.getOrNull()
            return if (body == null) {
                WebResourceResponse("text/plain", "utf-8", 404, "Not Found", emptyMap(), ByteArrayInputStream(ByteArray(0)))
            } else {
                WebResourceResponse(type, "utf-8", body)
            }
        }

        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            Log.w(TAG, "sayfa süreci kapandı")
            val open = room
            val parent = view.parent as? ViewGroup
            val context = holder?.baseContext
            shutdown()
            if (open != null && parent != null && context != null) parent.addView(attach(context, open))
            return true
        }
    }

    private object Chrome : WebChromeClient() {
        override fun onPermissionRequest(request: PermissionRequest) {
            val audio = arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE)
            if (request.resources.any { it !in audio }) return request.deny()
            fun answer(granted: Boolean) {
                if (!granted) return request.deny()
                request.grant(audio)
                app?.let { if (_voice.value.active) CallService.start(it) }
            }
            if (microphoneAllowed()) answer(true) else askMicrophone?.invoke(::answer) ?: request.deny()
        }
    }

    private fun microphoneAllowed() = app?.let {
        ContextCompat.checkSelfPermission(it, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
    } == true

    // ───── Sayfadan gelen istekler ─────

    private object Bridge {
        @JavascriptInterface
        fun post(text: String) {
            val request = runCatching { JSONObject(text) }.getOrNull() ?: return
            val args = request.optJSONObject("args") ?: JSONObject()
            when (request.optString("command")) {
                "ready" -> main.post {
                    ready = true
                    room?.let(::show)
                    while (queue.isNotEmpty()) run(queue.removeFirst())
                }
                "bell" -> app?.let { Notifications.setRoomSilent(it, args.optBoolean("silent")) }
                "voice" -> main.post {
                    follow(Voice(args.optBoolean("active"), args.optBoolean("muted"), args.optString("conversationId"), args.optString("title")))
                }
                else -> scope.launch {
                    val answer = try {
                        "{\"ok\":${handle(request.optString("command"), args)}}"
                    } catch (e: RoomError) {
                        failure(e.message, e.code)
                    } catch (e: NeedsApprovalException) {
                        failure(e.message, "needsApproval")
                    } catch (e: E2eeException) {
                        failure(e.message)
                    } catch (e: Exception) {
                        Log.w(TAG, "istek işlenemedi", e)
                        failure("Beklenmeyen bir hata oldu.")
                    }
                    main.post { run("Phone.reply(${request.optInt("id")}, ${js(answer)})") }
                }
            }
        }
    }

    private class RoomError(message: String, val code: String? = null) : Exception(message)

    private fun failure(message: String?, code: String? = null) =
        JSONObject().put("error", JSONObject().put("message", message ?: "Beklenmeyen bir hata oldu.").putOpt("code", code)).toString()

    private suspend fun send(method: String, path: String, body: Any? = null): String {
        val client = api ?: throw RoomError("Oturum kapalı.")
        return when (val r = client.send(method, path, body?.toString())) {
            is ApiResult.Success -> r.value
            is ApiResult.Error -> throw RoomError(
                r.message ?: when (r.errorKey) {
                    "call_full" -> "Arama dolu. En fazla 8 kişi konuşabilir."
                    "invalid_time" -> "Plan saati geçmişte ya da çok ileride."
                    else -> if (r.code == 429) "Çok hızlı gidiyorsun, biraz bekle." else "Sunucu isteği reddetti (${r.code})."
                },
                r.errorKey,
            )
            is ApiResult.Failure -> throw RoomError("Sunucuya ulaşılamadı. Bağlantını kontrol et.")
        }
    }

    private suspend fun handle(command: String, args: JSONObject): String {
        val conversation = args.optString("conversationId")
        val mine = args.optString("session")
        val call = "api/groups/$conversation/call"
        return when (command) {
            "room" -> room(conversation, args.getString("action"), args.optJSONObject("value"))
            "groupCall" -> send("GET", call)
            "turnCredentials" -> send("GET", "api/call/turn-credentials")
            "joinCall" -> {
                // Katılır katılmaz teklif gelebilir; oturum önceden bilinmeli.
                session = mine
                send("POST", "$call/$mine")
            }
            "beatCall" -> send("PUT", "$call/$mine", JSONObject().put("muted", args.optBoolean("muted")))
            "leaveCall" -> {
                if (session == mine) session = null
                send("DELETE", "$call/$mine")
            }
            "signalCall" -> {
                val signal = args.getJSONObject("signal")
                val to = args.getString("toSession")
                val kind = if (signal.optString("type") == "offer") ItemKind.CALL_OFFER else ItemKind.CALL_ANSWER
                val body = JSONObject().put("from", mine).put("to", to).put("signal", signal).toString()
                val sealed = E2ee.seal(args.getString("toUser"), kind, conversation, mine, body, System.currentTimeMillis())
                send("POST", "$call/$mine/signal", JSONObject().put("toSessionId", to).put("payload", sealed))
            }
            else -> throw RoomError("Bilinmeyen istek: $command")
        }
    }

    private suspend fun room(conversation: String, action: String, value: JSONObject?): String {
        val (method, path) = when (action) {
            "state" -> "GET" to ""
            "seen" -> "POST" to "/seen"
            "join" -> "POST" to "/seat"
            "leave" -> "DELETE" to "/seat"
            "goal" -> "PUT" to "/goal"
            "goalResult" -> "PUT" to "/goal/result"
            "dailyGoal" -> "PUT" to "/daily-goal"
            "start", "pause", "skip", "stop", "cheer" -> "POST" to "/$action"
            "settings", "plan" -> "PUT" to "/$action"
            "cancelPlan" -> "DELETE" to "/plan"
            "vote" -> "PUT" to "/plan/vote"
            "manager" -> "PUT" to "/managers/${value?.getString("userId")}"
            else -> throw RoomError("Bilinmeyen eylem: $action")
        }
        return send(method, "api/pomodoro/$conversation$path", value)
    }

    // ───── Canlı olaylar ─────

    fun online() = push(JSONObject().put("type", "online"))

    suspend fun event(name: String, json: String) {
        val value = runCatching { JSONTokener(json).nextValue() as? JSONObject }.getOrNull() ?: return
        when (name) {
            "PomodoroChanged" -> push(value.put("type", "room"))
            "PomodoroCheer" -> push(JSONObject().put("type", "cheer").put("cheer", value))
            "GroupCallChanged" -> push(JSONObject().put("type", "call").put("state", value))
            "RoomNotice" -> {
                // Uygulama ekrandayken bildirim yerine ses çalınır; oda hiç açılmamış olsa da.
                if (MessageBox.foreground.value) main.post { ensure() }
                if (MessageBox.foreground.value) push(value.put("type", "notice"))
            }
            "GroupCallSignal" -> signal(value)?.let { push(JSONObject().put("type", "signal").put("signal", it)) }
        }
    }

    // Oturumlar zarfın içindekiyle karşılaştırılır: sunucu eski bir teklifi yeni aramaya yapıştıramasın.
    private suspend fun signal(event: JSONObject): JSONObject? {
        val to = event.optString("toSessionId")
        val from = event.optString("fromSessionId")
        val sender = event.optString("fromUserId")
        val conversation = event.optString("conversationId")
        if (!to.equals(session, ignoreCase = true)) return null
        val item = try {
            E2ee.openCall(sender, event.optString("payload"))
        } catch (e: E2eeException) {
            Log.w(TAG, "arama sinyali açılamadı: ${e.message}")
            null
        } ?: return null
        val inner = runCatching { JSONObject(item.body) }.getOrNull() ?: return null
        val signal = inner.optJSONObject("signal") ?: return null
        val expected = when (item.kind) {
            ItemKind.CALL_OFFER -> "offer"
            ItemKind.CALL_ANSWER -> "answer"
            else -> return null
        }
        val genuine = item.conversationId.equals(conversation, ignoreCase = true) &&
            inner.optString("from").equals(from, ignoreCase = true) &&
            inner.optString("to").equals(to, ignoreCase = true) &&
            signal.optString("type") == expected
        if (!genuine) return null
        return JSONObject().put("conversationId", conversation).put("fromUserId", sender)
            .put("fromSession", from).put("signal", signal)
    }

    // ───── Arama sürerken ─────

    private fun follow(now: Voice) {
        val before = _voice.value
        _voice.value = now
        val ctx = app ?: return
        if (now.active && !before.active) {
            sound = CallSound(ctx).also { it.start() }
        }
        if (now.active && microphoneAllowed()) CallService.start(ctx)
        if (!now.active && before.active) {
            sound?.stop()
            sound = null
            CallService.stop(ctx)
        }
    }
}
