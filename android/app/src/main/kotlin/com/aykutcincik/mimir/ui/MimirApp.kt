package com.aykutcincik.mimir.ui

import android.Manifest
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import com.aykutcincik.mimir.crypto.DeviceRemoval
import com.aykutcincik.mimir.crypto.E2ee
import com.aykutcincik.mimir.crypto.E2eeException
import com.aykutcincik.mimir.crypto.MessageBox
import com.aykutcincik.mimir.data.SavedAuth
import com.aykutcincik.mimir.data.TokenKeeper
import com.aykutcincik.mimir.ui.components.SecurityBanner
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withTimeoutOrNull
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Chat
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.People
import androidx.compose.material.icons.filled.Person
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.Avatars
import com.aykutcincik.mimir.call.CallRing
import com.aykutcincik.mimir.call.CallWatch
import com.aykutcincik.mimir.call.RingingCall
import com.aykutcincik.mimir.call.group.GroupCalls
import com.aykutcincik.mimir.data.ApiResult
import com.aykutcincik.mimir.data.DataStoreTokenStorage
import com.aykutcincik.mimir.push.PushRegistrar
import com.aykutcincik.mimir.realtime.RealtimeClient
import com.aykutcincik.mimir.room.RoomHost
import com.aykutcincik.mimir.ui.call.ActiveCallBanner
import com.aykutcincik.mimir.ui.call.GroupCallScreen
import com.aykutcincik.mimir.ui.call.LockCover
import com.aykutcincik.mimir.ui.call.NO_MICROPHONE
import com.aykutcincik.mimir.ui.call.Pip
import com.aykutcincik.mimir.ui.call.RingScreen
import com.aykutcincik.mimir.ui.call.rememberPermitted
import com.aykutcincik.mimir.ui.components.MimirTab
import com.aykutcincik.mimir.ui.components.MimirTabFrame
import com.aykutcincik.mimir.util.VersionGate
import kotlinx.coroutines.launch

sealed interface Screen {
    data object Bootstrap : Screen
    data class ForceUpdate(val current: String, val min: String, val downloadUrl: String) : Screen
    data object Login : Screen
    data class DeviceRemoved(val userId: String) : Screen
    data object Register : Screen
    data object ResetPassword : Screen
    data class EmailSent(val email: String) : Screen
    data class Pending(val username: String) : Screen
    data class Authed(
        val accessToken: String,
        val username: String,
        val isAdmin: Boolean,
        val userId: String,
        val tab: AuthTab = AuthTab.Messages,
        val detail: AuthDetail? = null,
    ) : Screen
}

enum class AuthTab { Messages, Friends, Requests, Profile }

sealed interface AuthDetail {
    /** Sprint #14: conversationId-based. isGroup → header + send paths farklılaşır. */
    data class Chat(
        val conversationId: String,
        val displayName: String,
        val isGroup: Boolean,
    ) : AuthDetail
    data object AddFriend : AuthDetail
    data object Admin : AuthDetail
    data object ChangePassword : AuthDetail
    data object DeleteAccount : AuthDetail
    data object NewGroup : AuthDetail
    data class Room(val conversationId: String, val title: String, val plan: Boolean = false) : AuthDetail
    /** [back]: arama ekranından geri dönülecek yer. [join]: kullanıcı katılmayı zaten istedi. [direct]: birebir arama. */
    data class GroupCall(
        val conversationId: String, val title: String, val back: AuthDetail?, val join: Boolean = false, val direct: Boolean = false,
    ) : AuthDetail
    data class GroupDetail(val conversationId: String) : AuthDetail
    /** [peerUsername] boşsa kendi cihazlarımız. */
    data class Security(val peerUserId: String, val peerUsername: String?, val back: AuthDetail) : AuthDetail
    /** [encrypt]: sohbetteki çağrıdan gelindi, şifrelemeyi açma onayı hemen sorulur. */
    data class GroupSecurity(
        val conversationId: String, val title: String, val back: AuthDetail, val encrypt: Boolean = false,
    ) : AuthDetail
    data object Devices : AuthDetail
    data object Story : AuthDetail
}

@Composable
fun MimirApp() {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val storage = remember { DataStoreTokenStorage(ctx) }
    val api = remember { Apis.mimir() }

    var screen: Screen by remember { mutableStateOf<Screen>(Screen.Bootstrap) }

    val gateTriggered by VersionGate.triggered.collectAsState()
    LaunchedEffect(gateTriggered) {
        // Oturum silinmez: güncellemeden sonra yeniden giriş istenmesin.
        if (gateTriggered && screen !is Screen.ForceUpdate) {
            val info = (api.appVersion("android") as? ApiResult.Success)?.value
            screen = Screen.ForceUpdate(
                current = com.aykutcincik.mimir.BuildConfig.VERSION_NAME,
                min = info?.minSupportedVersion ?: "0.0.0",
                downloadUrl = info?.downloadUrl ?: "",
            )
            VersionGate.reset()
        }
    }

    LaunchedEffect(Unit) {
        TokenKeeper.install(ctx)
        val versionResp = api.appVersion("android")
        if (versionResp is ApiResult.Success) {
            val current = com.aykutcincik.mimir.BuildConfig.VERSION_NAME
            val min = versionResp.value.minSupportedVersion
            if (versionLessThan(current, min)) {
                screen = Screen.ForceUpdate(current, min, versionResp.value.downloadUrl)
                return@LaunchedEffect
            }
        }

        // Yukarıdaki dinleyici ekranı açar ve kalan oturumu temizler.
        if (DeviceRemoval.load(ctx) != null) return@LaunchedEffect

        val saved = storage.load()
        if (saved == null) {
            screen = Screen.Login
            return@LaunchedEffect
        }
        when (val r = TokenKeeper.current(ctx)) {
            is ApiResult.Success -> {
                scope.launch { PushRegistrar.register(r.value.accessToken) }
                screen = r.value.toScreen()
            }
            is ApiResult.Error -> {
                if (r.code == 426) {
                    val info = (api.appVersion("android") as? ApiResult.Success)?.value
                    screen = Screen.ForceUpdate(
                        current = com.aykutcincik.mimir.BuildConfig.VERSION_NAME,
                        min = info?.minSupportedVersion ?: "0.0.0",
                        downloadUrl = info?.downloadUrl ?: "",
                    )
                } else if (DeviceRemoval.userId.value != null) {
                    return@LaunchedEffect
                } else if (r.code == 401 || r.code == 403) {
                    TokenKeeper.clear(ctx)
                    screen = Screen.Login
                } else {
                    screen = saved.toScreen()
                }
            }
            // Bağlantı yokken oturum kapatılmaz; kayıtlı mesajlar okunabilir kalır.
            is ApiResult.Failure -> screen = saved.toScreen()
            null -> screen = Screen.Login
        }
    }

    val removedUser by DeviceRemoval.userId.collectAsState()
    LaunchedEffect(removedUser) {
        val userId = removedUser ?: return@LaunchedEffect
        GroupCalls.signOut()
        CallRing.signOut()
        RoomHost.signOut()
        screen = Screen.DeviceRemoved(userId)
        TokenKeeper.clear(ctx)
        E2ee.close()
    }

    // Ekran, temizlik bitmeden girişe dönmez; yoksa hemen yapılan yeni giriş de silinirdi.
    fun signOut(accessToken: String) {
        GroupCalls.leave()
        screen = Screen.Bootstrap
        scope.launch {
            withTimeoutOrNull(10_000) {
                PushRegistrar.unregister(accessToken)
                storage.load()?.let { api.logout(it.refreshToken) }
            }
            TokenKeeper.clear(ctx)
            GroupCalls.signOut()
            CallRing.signOut()
            RoomHost.signOut()
            Avatars.signOut()
            E2ee.close()
            screen = DeviceRemoval.userId.value?.let { Screen.DeviceRemoved(it) } ?: Screen.Login
        }
    }

    /** Hesap sunucudan silindi: bu telefondaki kimlik ve mesajlar da kalmaz. */
    fun accountDeleted(userId: String) {
        GroupCalls.leave()
        screen = Screen.Bootstrap
        scope.launch {
            TokenKeeper.clear(ctx)
            GroupCalls.signOut()
            CallRing.signOut()
            RoomHost.signOut()
            Avatars.signOut()
            E2ee.close()
            DeviceRemoval.erase(ctx, userId)
            screen = Screen.Login
        }
    }

    when (val s = screen) {
        is Screen.Bootstrap -> {
            Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
        }
        is Screen.ForceUpdate -> ForceUpdateScreen(
            currentVersion = s.current,
            minVersion = s.min,
            downloadUrl = s.downloadUrl,
        )
        is Screen.DeviceRemoved -> DeviceRemovedScreen(
            onErase = {
                screen = Screen.Bootstrap
                scope.launch {
                    Avatars.erase(ctx)
                    DeviceRemoval.erase(ctx, s.userId)
                    screen = Screen.Login
                }
            },
        )
        is Screen.Login -> LoginScreen(
            onLoggedIn = { auth ->
                val userId = extractSubFromJwt(auth.accessToken) ?: ""
                scope.launch {
                    TokenKeeper.save(ctx, auth, userId)
                    screen = Screen.Authed(auth.accessToken, auth.username, auth.isAdmin, userId)
                    PushRegistrar.register(auth.accessToken)
                }
            },
            onAccountPending = { username -> screen = Screen.Pending(username) },
            onGoToRegister = { screen = Screen.Register },
            onForgotPassword = { screen = Screen.ResetPassword },
        )
        is Screen.ResetPassword -> ResetPasswordScreen(onBack = { screen = Screen.Login })
        is Screen.Register -> RegisterScreen(
            onRegistered = { email -> screen = Screen.EmailSent(email) },
            onBackToLogin = { screen = Screen.Login },
        )
        is Screen.EmailSent -> EmailSentScreen(
            email = s.email,
            onBackToLogin = { screen = Screen.Login },
        )
        is Screen.Pending -> PendingScreen(
            username = s.username,
            onBack = { screen = Screen.Login },
        )
        is Screen.Authed -> AuthedScaffold(
            state = s,
            onUpdate = { screen = it },
            onLogout = { signOut(s.accessToken) },
            onForceLogout = { signOut(s.accessToken) },
            onAccountDeleted = { accountDeleted(s.userId) },
        )
    }
}

@Composable
private fun AuthedScaffold(
    state: Screen.Authed,
    onUpdate: (Screen.Authed) -> Unit,
    onLogout: () -> Unit,
    onForceLogout: () -> Unit,
    onAccountDeleted: () -> Unit,
) {
    val ctx = androidx.compose.ui.platform.LocalContext.current
    val scope = rememberCoroutineScope()
    val friendsApi = remember(state.accessToken) { Apis.friends(state.accessToken) }
    var pendingCount by remember { mutableIntStateOf(0) }

    // TEK RealtimeClient — Authed lifecycle. ChatScreen bunu paylaşır.
    val realtime = remember(state.accessToken) { RealtimeClient(state.accessToken) }
    remember(state.accessToken) {
        RoomHost.bind(ctx, state.accessToken, state.userId)
        GroupCalls.bind(ctx, state.accessToken, state.userId)
        CallRing.bind(ctx, state.accessToken, state.userId)
        CallWatch.start(ctx)
    }
    val groupCall by GroupCalls.state.collectAsState()
    val current by rememberUpdatedState(state)
    DisposableEffect(Unit) {
        RoomHost.openCall = { id, title ->
            onUpdate(current.copy(detail = AuthDetail.GroupCall(id, title, back = current.detail, join = true)))
        }
        onDispose { RoomHost.openCall = null }
    }
    LaunchedEffect(Unit) {
        GroupCalls.notices.collect { Toast.makeText(ctx, it, Toast.LENGTH_LONG).show() }
    }
    LaunchedEffect(state.accessToken) {
        realtime.events.collect { ev ->
            when (ev) {
                is RealtimeClient.RealtimeEvent.MemberRemoved -> if (ev.event.userId == current.userId) {
                    val gone = ev.event.conversationId
                    MessageBox.forget(current.userId, listOf(gone))
                    if (GroupCalls.state.value?.conversationId == gone) GroupCalls.leave()
                    val open = when (val d = current.detail) {
                        is AuthDetail.Chat -> d.conversationId
                        is AuthDetail.Room -> d.conversationId
                        is AuthDetail.GroupCall -> d.conversationId
                        is AuthDetail.GroupDetail -> d.conversationId
                        is AuthDetail.GroupSecurity -> d.conversationId
                        else -> null
                    }
                    if (open == gone) onUpdate(current.copy(detail = null))
                }
                is RealtimeClient.RealtimeEvent.Room -> {
                    RoomHost.event(ev.name, ev.json)
                    GroupCalls.event(ev.name, ev.json)
                    CallRing.event(ev.name, ev.json)
                }
                is RealtimeClient.RealtimeEvent.Connected -> {
                    RoomHost.online()
                    GroupCalls.online()
                    CallRing.online()
                }
                // Açık sohbet kendisi eşitler; kapalıyken de anahtar geride kalmasın.
                is RealtimeClient.RealtimeEvent.GroupKeysChanged ->
                    launch { MessageBox.sync(ctx.applicationContext, state.accessToken, state.userId) }
                is RealtimeClient.RealtimeEvent.FriendCodeRedeemed -> {
                    val friends = ev.event.status == "Friends"
                    if (!friends) pendingCount++
                    val text = if (friends) "@${ev.event.username} artık arkadaşın." else "@${ev.event.username} sana arkadaşlık isteği gönderdi."
                    Toast.makeText(ctx, text, Toast.LENGTH_LONG).show()
                }
                is RealtimeClient.RealtimeEvent.DevicesChanged -> launch {
                    try {
                        E2ee.refreshOwnDevices()
                    } catch (e: E2eeException) {
                        // Bir sonraki bağlanışta rehber zaten yeniden okunur.
                    }
                }
                else -> {}
            }
        }
    }
    LaunchedEffect(state.accessToken) {
        // Hub açılmadan hazır olmalı; yoksa ilk gelen arama çözülemez.
        E2ee.attach(ctx.applicationContext, state.accessToken, state.userId)
        // Fotoğraflar cihazda şifreli durur; depo açılmadan okunamaz.
        Avatars.bind(ctx, state.accessToken, state.userId)
        launch { Avatars.refresh() }
        realtime.keepConnected {
            val r = TokenKeeper.current(ctx)
            if (r is ApiResult.Error && r.code == 401) onForceLogout()
        }
    }
    // Her (yeniden) bağlanışta anahtarlar tamamlanır ve kopukken birikenler indirilir.
    LaunchedEffect(state.accessToken) {
        realtime.events.collect { ev ->
            if (ev is RealtimeClient.RealtimeEvent.Connected) {
                E2ee.sync(ctx.applicationContext, state.accessToken, state.userId)
                launch { Avatars.refresh() }
                MessageBox.sync(ctx.applicationContext, state.accessToken, state.userId)
            }
        }
    }
    DisposableEffect(state.accessToken) {
        onDispose {
            // Ekranın kapsamı bu anda iptal edilir; bağlantı onsuz kapatılmalı.
            CoroutineScope(Dispatchers.IO).launch { realtime.stop() }
        }
    }
    val storeBroken by E2ee.broken.collectAsState()
    val ownDeviceWaiting by E2ee.ownDeviceWaiting.collectAsState()
    if (storeBroken) {
        BrokenStoreDialog(
            onReset = { scope.launch { E2ee.reset(ctx.applicationContext, state.accessToken, state.userId) } },
            onLogout = onLogout,
        )
    }
    val withMicrophone = rememberPermitted(Manifest.permission.RECORD_AUDIO, NO_MICROPHONE)
    LaunchedEffect(state.accessToken) {
        when (val r = friendsApi.listPendingRequests()) {
            is ApiResult.Success -> pendingCount = r.value.count { it.direction == "Incoming" }
            else -> {}
        }
    }

    val ringing by CallRing.calls.collectAsState()
    val small by Pip.small.collectAsState()
    val overLock by LockCover.over.collectAsState()
    val lockedCall by LockCover.call.collectAsState()
    fun answer(call: RingingCall) = withMicrophone {
        LockCover.answered()
        CallRing.take(call)
        val before = current.detail.let { if (it is AuthDetail.GroupCall) it.back else it }
        GroupCalls.join(call.conversationId, call.caller, direct = true)
        onUpdate(current.copy(detail = AuthDetail.GroupCall(call.conversationId, call.caller, back = before, direct = true)))
    }
    val wanted by CallRing.answered.collectAsState()
    LaunchedEffect(wanted) {
        val call = CallRing.find(wanted ?: return@LaunchedEffect)
        if (call != null) answer(call) else GroupCalls.notice("Arama sona ermiş.")
        CallRing.answerHandled()
    }
    val incoming = ringing.firstOrNull()?.takeIf { !small }
    // Altta kalan ekran silinmez, yalnızca gizlenir: yazılmakta olan mesaj kaybolmasın.
    val hidden = incoming != null || (overLock && !lockedCall)
    Box(Modifier.fillMaxSize()) {
        Box(if (hidden) Modifier.fillMaxSize().drawWithContent {}.clearAndSetSemantics {} else Modifier.fillMaxSize()) {
            AuthedContent(state, realtime, groupCall, pendingCount, ownDeviceWaiting, onUpdate, onLogout, onForceLogout, onAccountDeleted)
        }
        if (incoming != null) {
            RingScreen(
                caller = incoming.caller,
                inCall = groupCall != null,
                onDecline = { CallRing.decline(ctx.applicationContext, incoming) },
                onAnswer = { answer(incoming) },
            )
        }
    }
}

@Composable
private fun AuthedContent(
    state: Screen.Authed,
    realtime: RealtimeClient,
    groupCall: GroupCalls.Active?,
    pendingCount: Int,
    ownDeviceWaiting: Boolean,
    onUpdate: (Screen.Authed) -> Unit,
    onLogout: () -> Unit,
    onForceLogout: () -> Unit,
    onAccountDeleted: () -> Unit,
) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val current by rememberUpdatedState(state)
    val withMicrophone = rememberPermitted(Manifest.permission.RECORD_AUDIO, NO_MICROPHONE)
    fun openGroupCall(active: GroupCalls.Active) =
        onUpdate(state.copy(detail = AuthDetail.GroupCall(active.conversationId, active.title, back = state.detail, direct = active.direct)))

    // Detail screen has priority — no bottom bar shown.
    val detail = state.detail
    if (detail != null) {
        // Oda sayfası şerit çıkıp kaybolurken yeniden kurulmasın: çerçeve hep aynı kalır.
        val banner = groupCall?.takeIf { detail !is AuthDetail.GroupCall }
        Column(Modifier.fillMaxSize()) {
            if (banner != null) ActiveCallBanner(banner, Modifier.statusBarsPadding()) { openGroupCall(banner) }
            Box(if (banner != null) Modifier.weight(1f).consumeWindowInsets(WindowInsets.statusBars) else Modifier.weight(1f)) {
                when (detail) {
                    is AuthDetail.Chat -> {
                        ChatScreen(
                            accessToken = state.accessToken,
                            currentUserId = state.userId,
                            conversationId = detail.conversationId,
                            displayName = detail.displayName,
                            isGroup = detail.isGroup,
                            realtime = realtime,
                            onBack = { onUpdate(state.copy(detail = null)) },
                            onOpenGroupDetail = if (detail.isGroup) {
                                { onUpdate(state.copy(detail = AuthDetail.GroupDetail(detail.conversationId))) }
                            } else null,
                            onStartCall = if (!detail.isGroup) {
                                {
                                    withMicrophone {
                                        // Süren başka arama varsa kapanacağını önce arama ekranı söyler.
                                        if (GroupCalls.state.value == null) {
                                            GroupCalls.join(detail.conversationId, detail.displayName, direct = true)
                                        }
                                        val call = AuthDetail.GroupCall(
                                            detail.conversationId, detail.displayName, back = detail, direct = true,
                                        )
                                        onUpdate(current.copy(detail = call))
                                    }
                                }
                            } else null,
                            onOpenRoom = { title, pomodoro, plan ->
                                val next = if (pomodoro) AuthDetail.Room(detail.conversationId, title, plan)
                                else AuthDetail.GroupCall(detail.conversationId, title, back = detail)
                                onUpdate(state.copy(detail = next))
                            },
                            onOpenSecurity = { peerId ->
                                onUpdate(state.copy(detail = AuthDetail.Security(peerId, detail.displayName, detail)))
                            },
                            onOpenGroupSecurity = { title, encrypt ->
                                onUpdate(
                                    state.copy(
                                        detail = AuthDetail.GroupSecurity(detail.conversationId, title, detail, encrypt),
                                    )
                                )
                            },
                        )
                    }
                    is AuthDetail.Security -> SecurityScreen(
                        userId = detail.peerUserId,
                        username = detail.peerUsername,
                        onBack = { onUpdate(state.copy(detail = detail.back)) },
                    )
                    is AuthDetail.GroupSecurity -> GroupSecurityScreen(
                        currentUserId = state.userId,
                        conversationId = detail.conversationId,
                        title = detail.title,
                        onBack = { onUpdate(state.copy(detail = detail.back)) },
                        onReview = { id, name ->
                            onUpdate(state.copy(detail = AuthDetail.Security(id, name, detail.copy(encrypt = false))))
                        },
                        startsEncrypting = detail.encrypt,
                    )
                    AuthDetail.Devices -> SecurityScreen(
                        userId = state.userId,
                        username = null,
                        onBack = { onUpdate(state.copy(detail = null)) },
                    )
                    AuthDetail.Story -> StoryScreen(onBack = { onUpdate(state.copy(detail = null)) })
                    AuthDetail.AddFriend -> AddFriendScreen(
                        accessToken = state.accessToken,
                        onBack = { onUpdate(state.copy(detail = null)) },
                        onRequestSent = { onUpdate(state.copy(detail = null)) },
                    )
                    AuthDetail.Admin -> AdminScreen(
                        accessToken = state.accessToken,
                        onBack = { onUpdate(state.copy(detail = null)) },
                    )
                    AuthDetail.ChangePassword -> ChangePasswordScreen(
                        accessToken = state.accessToken,
                        onBack = { onUpdate(state.copy(detail = null)) },
                        onSuccessRequireRelogin = onForceLogout,
                    )
                    AuthDetail.DeleteAccount -> DeleteAccountScreen(
                        accessToken = state.accessToken,
                        onBack = { onUpdate(state.copy(detail = null)) },
                        onDeleted = onAccountDeleted,
                    )
                    AuthDetail.NewGroup -> CreateGroupScreen(
                        accessToken = state.accessToken,
                        onBack = { onUpdate(state.copy(detail = null)) },
                        onCreated = { convId, name, pomodoro ->
                            onUpdate(state.copy(detail = if (pomodoro) AuthDetail.Room(convId, name) else AuthDetail.Chat(convId, name, isGroup = true)))
                        },
                    )
                    is AuthDetail.Room -> RoomScreen(
                        conversationId = detail.conversationId,
                        title = detail.title,
                        plan = detail.plan,
                        onBack = { onUpdate(state.copy(detail = AuthDetail.Chat(detail.conversationId, detail.title, isGroup = true))) },
                    )
                    is AuthDetail.GroupCall -> key(detail.conversationId) {
                        GroupCallScreen(
                            conversationId = detail.conversationId,
                            title = detail.title,
                            myName = state.username,
                            autoJoin = detail.join,
                            onBack = { LockCover.leave(ctx) { onUpdate(current.copy(detail = detail.back)) } },
                            direct = detail.direct,
                            onLeft = {
                                onUpdate(current.copy(detail = detail.back))
                                LockCover.finished()
                            },
                        )
                    }
                    is AuthDetail.GroupDetail -> GroupDetailScreen(
                        accessToken = state.accessToken,
                        currentUserId = state.userId,
                        conversationId = detail.conversationId,
                        onBack = { onUpdate(state.copy(detail = AuthDetail.Chat(detail.conversationId, "", true))) },
                        onLeft = { onUpdate(state.copy(detail = null)) },
                        onOpenSecurity = { title ->
                            onUpdate(
                                state.copy(detail = AuthDetail.GroupSecurity(detail.conversationId, title, detail))
                            )
                        },
                        onReview = { id, name ->
                            onUpdate(state.copy(detail = AuthDetail.Security(id, name, detail)))
                        },
                    )
                }
            }
        }
        return
    }

    // Aramadayken geri tuşu uygulamayı kapatıp aramayı düşürmesin.
    BackHandler(enabled = groupCall != null) { Pip.stepAside(ctx) }

    val tabs = listOf(
        MimirTab(AuthTab.Messages.name, "Mesajlar", Icons.AutoMirrored.Filled.Chat),
        MimirTab(AuthTab.Friends.name, "Arkadaşlar", Icons.Filled.People),
        MimirTab(AuthTab.Requests.name, "İstekler", Icons.Filled.Notifications, badge = pendingCount),
        MimirTab(AuthTab.Profile.name, "Profilim", Icons.Filled.Person),
    )

    MimirTabFrame(
        tabs = tabs,
        selectedKey = state.tab.name,
        onSelect = { key ->
            val newTab = AuthTab.valueOf(key)
            if (newTab != state.tab) onUpdate(state.copy(tab = newTab))
        },
    ) {
        groupCall?.let { active -> ActiveCallBanner(active) { openGroupCall(active) } }
        if (ownDeviceWaiting) {
            SecurityBanner(
                text = "Hesabında onayını bekleyen bir cihaz var. O cihaz senin mesajlarını şimdilik alamıyor.",
                action = "İncele",
                onClick = { onUpdate(state.copy(detail = AuthDetail.Devices)) },
            )
        }
        when (state.tab) {
            AuthTab.Messages -> ChatListScreen(
                accessToken = state.accessToken,
                onOpenChat = { convId, displayName, isGroup ->
                    onUpdate(state.copy(detail = AuthDetail.Chat(convId, displayName, isGroup)))
                },
                onNewChat = { onUpdate(state.copy(tab = AuthTab.Friends)) },
                currentUserId = state.userId,
            )
            AuthTab.Friends -> FriendsScreen(
                accessToken = state.accessToken,
                onAddFriend = { onUpdate(state.copy(detail = AuthDetail.AddFriend)) },
                onOpenChat = { peerId, peerUsername ->
                    // DM idempotent — backend zaten varsa onu döner
                    scope.launch {
                        val msgApi = Apis.messaging(state.accessToken)
                        when (val r = msgApi.createDm(peerId)) {
                            is ApiResult.Success -> {
                                // Türü ve karşı tarafı biz biliyoruz: sunucu grup gösterip düz metin gönderttiremesin.
                                try {
                                    E2ee.rememberDirect(r.value.id, peerId)
                                } catch (_: E2eeException) {
                                    // Şifreleme hazır değilse sohbet yine açılır; gönderme ayrıca denetlenir.
                                }
                                onUpdate(
                                    state.copy(detail = AuthDetail.Chat(r.value.id, peerUsername, isGroup = false))
                                )
                            }
                            else -> {}
                        }
                    }
                },
                onNewGroup = { onUpdate(state.copy(detail = AuthDetail.NewGroup)) },
            )
            AuthTab.Requests -> FriendRequestsScreen(accessToken = state.accessToken)
            AuthTab.Profile -> ProfileTab(
                accessToken = state.accessToken,
                isAdmin = state.isAdmin,
                onChangePassword = { onUpdate(state.copy(detail = AuthDetail.ChangePassword)) },
                onDeleteAccount = { onUpdate(state.copy(detail = AuthDetail.DeleteAccount)) },
                onOpenDevices = { onUpdate(state.copy(detail = AuthDetail.Devices)) },
                onOpenStory = { onUpdate(state.copy(detail = AuthDetail.Story)) },
                onOpenAdmin = if (state.isAdmin) {
                    { onUpdate(state.copy(detail = AuthDetail.Admin)) }
                } else null,
                onLogout = onLogout,
            )
        }
    }
}

private fun SavedAuth.toScreen() = Screen.Authed(accessToken, username, isAdmin, userId)

private fun versionLessThan(a: String, b: String): Boolean {
    val ap = a.split(".").map { it.toIntOrNull() ?: 0 }
    val bp = b.split(".").map { it.toIntOrNull() ?: 0 }
    for (i in 0 until maxOf(ap.size, bp.size)) {
        val av = ap.getOrElse(i) { 0 }
        val bv = bp.getOrElse(i) { 0 }
        if (av < bv) return true
        if (av > bv) return false
    }
    return false
}

private fun extractSubFromJwt(jwt: String): String? = runCatching {
    val parts = jwt.split('.')
    if (parts.size < 2) return@runCatching null
    val payload = parts[1]
    val padded = payload.replace('-', '+').replace('_', '/').let {
        val rem = it.length % 4
        if (rem == 0) it else it + "=".repeat(4 - rem)
    }
    val decoded = String(java.util.Base64.getDecoder().decode(padded))
    Regex(""""sub"\s*:\s*"([^"]+)"""").find(decoded)?.groupValues?.get(1)
}.getOrNull()
