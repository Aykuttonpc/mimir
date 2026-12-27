package com.aykutcincik.mimir.call

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.util.Log
import com.aykutcincik.mimir.call.group.GroupCalls
import com.aykutcincik.mimir.call.webrtc.session.CallSession
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

/** Bildirimde gösterilecek arama; birebir arama öne geçer. */
fun ongoing(direct: CallSession.State, muted: Boolean, shown: CallSession.Shown, group: GroupCalls.Active?): Ongoing? {
    val peer = when (direct) {
        is CallSession.State.Outgoing -> direct.peerUsername
        is CallSession.State.Connecting -> direct.peerUsername
        is CallSession.State.Connected -> direct.peerUsername
        else -> null
    }
    if (peer != null) {
        return Ongoing("@$peer", false, muted, shown == CallSession.Shown.CAMERA, shown == CallSession.Shown.SCREEN)
    }
    val view = group?.call?.view
    return group?.let { Ongoing(it.title, true, it.call.muted, view?.camera == true, view?.screen == true) }
}

/** Aramaların cihazla ilişkisi: bildirim, telefon görüşmesi, ağ değişimi. Ekran kapalıyken de çalışır. */
object CallWatch {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private var started = false

    @Synchronized
    fun start(ctx: Context) {
        if (started) return
        started = true
        val app = ctx.applicationContext
        scope.launch {
            combine(CallManager.state, CallManager.muted, CallManager.shown, GroupCalls.state, ::ongoing).collect { CallService.show(app, it) }
        }
        scope.launch {
            CallDevices.audio(app).held.collect {
                GroupCalls.setHeld(it)
                CallManager.setHeld(it)
            }
        }
        scope.launch {
            // İki arama aynı mikrofonu paylaşamaz; birebir arama öne geçer.
            CallManager.state.collect {
                if (it is CallSession.State.Outgoing || it is CallSession.State.Connecting || it is CallSession.State.Connected) GroupCalls.leave()
            }
        }
        followNetwork(app)
    }

    private fun followNetwork(app: Context) {
        val manager = app.getSystemService(ConnectivityManager::class.java) ?: return
        val callback = object : ConnectivityManager.NetworkCallback() {
            private var last: Network? = null
            override fun onAvailable(network: Network) {
                if (last != null && last != network) GroupCalls.networkChanged()
                last = network
            }
        }
        runCatching { manager.registerDefaultNetworkCallback(callback) }
            .onFailure { Log.w("MimirCall", "ağ izlenemiyor", it) }
    }
}
