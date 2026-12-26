package com.aykutcincik.mimir.call

import android.annotation.SuppressLint
import android.content.Context
import com.aykutcincik.mimir.call.webrtc.audio.CallAudioManager
import com.aykutcincik.mimir.call.webrtc.peer.StreamPeerConnectionFactory

/** Birebir ve grup aramasının ortak WebRTC motoru ve ses yönetimi; ikisi aynı mikrofonu kullanır. */
@SuppressLint("StaticFieldLeak") // Yalnızca uygulama bağlamı tutulur.
object CallDevices {
    private var factory: StreamPeerConnectionFactory? = null
    private var audio: CallAudioManager? = null

    @Synchronized
    fun factory(ctx: Context): StreamPeerConnectionFactory =
        factory ?: StreamPeerConnectionFactory(ctx.applicationContext).also { factory = it }

    @Synchronized
    fun audio(ctx: Context): CallAudioManager =
        audio ?: CallAudioManager(ctx.applicationContext).also { audio = it }
}
