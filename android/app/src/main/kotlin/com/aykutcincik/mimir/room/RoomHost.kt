package com.aykutcincik.mimir.room

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.content.MutableContextWrapper
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.Avatars
import com.aykutcincik.mimir.call.group.GroupCallEngine
import com.aykutcincik.mimir.call.group.GroupCalls
import com.aykutcincik.mimir.crypto.MessageBox
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.RoomApi
import com.aykutcincik.mimir.push.Notifications
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener
import java.io.ByteArrayInputStream

/**
 * Pomodoro odasını çizen sayfayı barındırır. Tek ve kalıcıdır: başka ekrandayken de
 * odanın sesi duyulsun ve dönünce kaldığı yerden sürsün diye.
 */
@SuppressLint("StaticFieldLeak") // Ekran ayrılınca bağlam uygulamanınkine döner (detach).
object RoomHost {
    data class Room(val id: String, val title: String, val dark: Boolean, val plan: Boolean = false)

    /** Odasız açılış: sayfa yalnızca Mimir'in Hikâyesi'ni gösterir. */
    val STORY = Room("", "Mimir’in Hikâyesi", dark = true)

    private const val TAG = "MimirRoom"
    private const val ORIGIN = "https://appassets.androidplatform.net/"
    private val FILES = mapOf(
        "room.html" to "text/html", "style.css" to "text/css", "room.css" to "text/css",
        "dom.js" to "text/javascript", "room.js" to "text/javascript", "levels.js" to "text/javascript",
        "lessons.js" to "text/javascript", "board.js" to "text/javascript", "phone.js" to "text/javascript",
        "tur.js" to "text/javascript", "tur-sahne.js" to "text/javascript",
        "hikaye.css" to "text/css", "hikaye.js" to "text/javascript", "hikaye-metin.js" to "text/javascript",
        "hikaye-sahne.js" to "text/javascript", "hikaye-bolumler.js" to "text/javascript", "hikaye-heykel.js" to "text/javascript",
        "hikaye-arac.js" to "text/javascript", "hikaye-devam.js" to "text/javascript",
        "three/three.module.min.js" to "text/javascript", "three/three.core.min.js" to "text/javascript",
    )
    private val PICTURE = Regex("odul/[a-z-]+\\.webp")
    private val MONTH = Regex("\\d{4}-\\d{2}")
    private val MODEL = Regex("odul/(tur|hikaye)-[a-z-]+\\.glb")

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val main = Handler(Looper.getMainLooper())

    /** Odadaki "aramaya katıl" düğmesi; arama ekranını uygulama açar. Ana iş parçacığında çağrılır. */
    var openCall: ((conversationId: String, title: String) -> Unit)? = null

    /** Sayfadaki Sohbet sekmesi. Ana iş parçacığında çağrılır. */
    var openChat: (() -> Unit)? = null

    /** Hikâye sayfanın içinden kapatıldı. Ana iş parçacığında çağrılır. */
    var closeStory: (() -> Unit)? = null

    private var app: Context? = null
    private var userId = ""
    @Volatile private var api: RoomApi? = null

    // Yalnızca ana iş parçacığında dokunulur.
    private var web: WebView? = null
    private var holder: MutableContextWrapper? = null
    private var ready = false
    private var room: Room? = null
    private val queue = ArrayDeque<String>()
    private var following: Job? = null

    fun bind(ctx: Context, accessToken: String, userId: String) {
        app = ctx.applicationContext
        if (this.userId != userId) {
            shutdown()
            this.userId = userId
        }
        api = Apis.room(accessToken)
        if (following == null) following = scope.launch { followCall() }
    }

    /** Odadaki masalar kimin konuştuğunu gösterir; onu uygulamadaki arama bilir. */
    private suspend fun followCall() = GroupCalls.state.map(::voice).distinctUntilChanged().collect { push(JSONObject(it)) }

    private fun voice(active: GroupCalls.Active?): String {
        val speaking = active?.call?.speaking.orEmpty()
        val talking = active?.call?.view?.peers.orEmpty().filter { it.session in speaking }.map { it.userId } +
            listOfNotNull(userId.takeIf { GroupCallEngine.ME in speaking })
        return JSONObject().put("type", "voice")
            .put("conversationId", active?.conversationId ?: JSONObject.NULL).put("speaking", JSONArray(talking)).toString()
    }

    /** Çıkışta sayfa silinir. */
    fun signOut() = main.post { shutdown(); userId = "" }.let { }

    private fun shutdown() {
        ready = false
        room = null
        queue.clear()
        web?.let { (it.parent as? ViewGroup)?.removeView(it); it.destroy() }
        web = null
        holder = null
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

    /** Odada geri tuşu önce açık pencereyi (pano, defter, hikâye) kapatır. */
    fun back(leave: () -> Unit) {
        val page = web?.takeIf { ready } ?: return leave()
        page.evaluateJavascript("Phone.dismiss()") { if (it != "true") leave() }
    }

    /** Geri tuşu önce hikâyenin kartını ve bölümünü kapatır; sayfa hazır değilse ekranı. */
    fun back() {
        if (ready) run("Phone.back()") else closeStory?.invoke()
    }

    private fun show(open: Room) {
        if (open == STORY) return run("Phone.story(${js(JSONObject().put("id", userId))})")
        val chat = JSONObject()
            .put("me", JSONObject().put("id", userId))
            .put("id", open.id).put("title", open.title).put("pomodoro", true).put("dark", open.dark)
            .put("view", if (open.plan) "plan" else "room")
        run("Phone.open(${js(chat)})")
        run("Phone.push(${js(voice(GroupCalls.state.value))})")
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
            view.webViewClient = Pages
            view.addJavascriptInterface(Bridge, "MimirNative")
            view.loadUrl(ORIGIN + "room.html")
        }
    }

    private object Pages : WebViewClient() {
        // Sayfa yalnızca paketteki dosyalardan oluşur; ağa kendisi çıkamaz.
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
            val name = request.url.toString().removePrefix(ORIGIN)
            val type = FILES[name] ?: "image/webp".takeIf { PICTURE.matches(name) }
                ?: "model/gltf-binary".takeIf { MODEL.matches(name) }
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
                "closeStory" -> main.post { if (room == STORY) closeStory?.invoke() }
                "openChat" -> main.post { openChat?.invoke() }
                "youtube" -> youtube(args.optString("video"), args.optInt("seconds"))
                "openCall" -> main.post { openCall?.invoke(args.optString("conversationId"), args.optString("title")) }
                else -> scope.launch {
                    val answer = try {
                        "{\"ok\":${handle(request.optString("command"), args)}}"
                    } catch (e: RoomError) {
                        failure(e.message, e.code)
                    } catch (e: Exception) {
                        Log.w(TAG, "istek işlenemedi", e)
                        failure("Beklenmeyen bir hata oldu.")
                    }
                    main.post { run("Phone.reply(${request.optInt("id")}, ${js(answer)})") }
                }
            }
        }
    }

    private fun youtube(video: String, seconds: Int) {
        if (!Regex("[A-Za-z0-9_-]{11}").matches(video)) return
        val page = Uri.parse("https://www.youtube.com/watch?v=$video&t=${seconds}s")
        main.post { runCatching { app?.startActivity(Intent(Intent.ACTION_VIEW, page).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) } }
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
                    "invalid_time" -> "Tarih ya da saat geçmişte veya çok ileride."
                    "list_item_gone" -> "Bu ders ya da hedef artık listende yok."
                    "invalid_name" -> "Boş bırakılamaz."
                    "too_many_lessons" -> "En çok 20 ders ekleyebilirsin."
                    "card_gone" -> "Bu iş artık panoda yok ya da bitmiş."
                    "session_gone" -> "Bu oturum artık takvimde yok."
                    "session_over" -> "Bu oturumun zamanı geçti."
                    "too_many_sessions" -> "Takvimde en çok 100 oturum bekleyebilir."
                    "timer_running" -> "Sayaç zaten çalışıyor."
                    "invalid_video" -> "Bu bir YouTube video bağlantısı değil."
                    "no_music" -> "Odada çalan müzik yok."
                    "invalid_tags" -> "Bir işe en çok 5 etiket konur, her biri en çok 24 harf."
                    "card_taken" -> "Bu işi başka biri üstlenmiş."
                    "too_many_cards" -> "Pano dolu. Bitmeyen işlerden bazılarını silip yer aç."
                    "not_yours" -> "Bu işi yalnızca açan kişi ya da grup yöneticisi silebilir."
                    "not_member" -> "Seçtiğin kişi artık grupta değil."
                    "invalid_state" -> "Bu iş bu sütuna taşınamaz."
                    "too_many_tasks" -> "En çok 200 hedef tutabilirsin. Bitenleri silip yer aç."
                    else -> if (r.code == 429) "Çok hızlı gidiyorsun, biraz bekle." else "Sunucu isteği reddetti (${r.code})."
                },
                r.errorKey,
            )
            is ApiResult.Failure -> throw RoomError("Sunucuya ulaşılamadı. Bağlantını kontrol et.")
        }
    }

    private suspend fun handle(command: String, args: JSONObject): String {
        val conversation = args.optString("conversationId")
        return when (command) {
            "room" -> room(conversation, args.getString("action"), args.optJSONObject("value"))
            "avatars" -> {
                Avatars.refresh()
                JSONArray(Avatars.photos.map { (name, photo) -> JSONObject().put("username", name).put("jpeg", photo.jpeg) }).toString()
            }
            "conversations" -> send("GET", "api/conversations")
            "groupCall" -> send("GET", "api/groups/$conversation/call")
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
            "pickLesson" -> "PUT" to "/lesson"
            "addLesson" -> "POST" to "/lessons"
            "renameLesson" -> "PUT" to "/lessons/${value?.getString("lessonId")}"
            "deleteLesson" -> "DELETE" to "/lessons/${value?.getString("lessonId")}"
            "addTask" -> "POST" to "/tasks"
            "tickTask" -> "PUT" to "/tasks/${value?.getString("taskId")}"
            "deleteTask" -> "DELETE" to "/tasks/${value?.getString("taskId")}"
            "clearTasks" -> "POST" to "/tasks/clear"
            "board" -> "GET" to "/board"
            "logbook" -> "GET" to "/logbook" + value?.optString("month").orEmpty().let { if (MONTH.matches(it)) "?month=$it" else "" }
            "addCard" -> "POST" to "/cards"
            "editCard" -> "PUT" to "/cards/${value?.getString("cardId")}"
            "moveCard" -> "PUT" to "/cards/${value?.getString("cardId")}/state"
            "deleteCard" -> "DELETE" to "/cards/${value?.getString("cardId")}"
            "start", "pause", "skip", "stop", "cheer" -> "POST" to "/$action"
            "settings" -> "PUT" to "/settings"
            "music" -> "PUT" to "/music"
            "calendar" -> "GET" to "/calendar"
            "addSession" -> "POST" to "/calendar"
            "deleteSession" -> "DELETE" to "/calendar/${value?.getString("sessionId")}"
            "voteSession" -> "PUT" to "/calendar/${value?.getString("sessionId")}/vote"
            "startSession" -> "POST" to "/calendar/${value?.getString("sessionId")}/start"
            "manager" -> "PUT" to "/managers/${value?.getString("userId")}"
            else -> throw RoomError("Bilinmeyen eylem: $action")
        }
        return send(method, "api/pomodoro/$conversation$path", value.takeIf { method == "POST" || method == "PUT" })
    }

    // ───── Canlı olaylar ─────

    fun online() {
        push(JSONObject().put("type", "online"))
        // Bağlantı koptuğu sırada aramaya girip çıkanlar bildirilmez.
        main.post {
            val open = room?.takeIf { it != STORY } ?: return@post
            scope.launch {
                runCatching { JSONObject(send("GET", "api/groups/${open.id}/call")) }.onSuccess { push(JSONObject().put("type", "call").put("state", it)) }
            }
        }
    }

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
        }
    }
}
