package com.aykutcincik.mimir.call

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.util.Log
import com.aykutcincik.mimir.call.group.GroupCalls
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

/** Bildirimde gösterilecek arama. */
fun ongoing(active: GroupCalls.Active?): Ongoing? = active?.let {
    val view = it.call.view
    Ongoing(it.title, !it.direct, it.call.muted, view?.camera == true, view?.screen == true)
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
            GroupCalls.state.collect { CallService.show(app, ongoing(it)) }
        }
        scope.launch {
            CallDevices.audio(app).held.collect { GroupCalls.setHeld(it) }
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
