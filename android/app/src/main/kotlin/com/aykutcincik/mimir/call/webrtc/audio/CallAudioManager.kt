/*
 * Adapted from GetStream/webrtc-in-jetpack-compose (Apache 2.0)
 * Original: io.getstream.webrtc.sample.compose.webrtc.audio.{AudioSwitch, AudioManagerAdapterImpl,
 *           AudioFocusRequestWrapper}
 */
package com.aykutcincik.mimir.call.webrtc.audio

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import androidx.core.content.getSystemService
import com.aykutcincik.mimir.call.webrtc.utils.taggedLogger
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** Sesin çalacağı yer. Sıra, yeni bir aygıt takılınca hangisinin seçileceğini de belirler. */
enum class AudioRoute { WIRED, BLUETOOTH, SPEAKER, EARPIECE }

data class AudioRoutes(val available: List<AudioRoute> = emptyList(), val current: AudioRoute? = null)

/** Kulaklık takılınca ona geçilir; seçili aygıt çıkınca hoparlöre dönülür. */
fun nextRoute(before: List<AudioRoute>, after: List<AudioRoute>, current: AudioRoute?): AudioRoute? {
    val arrived = after.filter { it !in before && (it == AudioRoute.WIRED || it == AudioRoute.BLUETOOTH) }
    return when {
        arrived.isNotEmpty() -> arrived.min()
        current in after -> current
        else -> after.minOrNull()
    }
}

/**
 * Aramanın ses odağı, modu ve yönü. Bütün durum ana iş parçacığında değişir.
 * WebRTC'nin çalması için odak ve MODE_IN_COMMUNICATION, kayıttan önce alınmalıdır.
 */
class CallAudioManager(context: Context) {
    private val logger by taggedLogger("Mimir.CallAudio")
    private val audioManager: AudioManager? = context.getSystemService()
    private val main = Handler(Looper.getMainLooper())

    // Kulağa götürülünce ekran kapanır; yanakla düğmeye basılmasın.
    private val proximity = context.getSystemService<PowerManager>()
        ?.takeIf { it.isWakeLockLevelSupported(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK) }
        ?.newWakeLock(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK, "mimir:arama")
        ?.apply { setReferenceCounted(false) }

    private val _routes = MutableStateFlow(AudioRoutes())
    val routes: StateFlow<AudioRoutes> = _routes

    private val _held = MutableStateFlow(false)

    /** Telefon görüşmesi ya da başka bir arama sesi aldı. */
    val held: StateFlow<Boolean> = _held

    private var focusRequest: AudioFocusRequest? = null
    private var savedAudioMode = AudioManager.MODE_NORMAL
    private var savedIsMicrophoneMute = false
    private var savedIsSpeakerphoneOn = false
    private var owner: Any? = null
    private val active get() = owner != null
    private var focusLost = false
    private var onScreen = false

    private val focusListener = AudioManager.OnAudioFocusChangeListener { change ->
        logger.i { "audio focus change: $change" }
        when (change) {
            AudioManager.AUDIOFOCUS_GAIN -> focusLost = false
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> focusLost = true
        }
        check()
    }

    private val devices = object : AudioDeviceCallback() {
        override fun onAudioDevicesAdded(added: Array<out AudioDeviceInfo>?) = refresh()
        override fun onAudioDevicesRemoved(removed: Array<out AudioDeviceInfo>?) = refresh()
    }

    // Telefon görüşmesi her cihazda odak olayı üretmez; modu ayrıca yoklanır.
    private val watch = object : Runnable {
        override fun run() {
            if (!active) return
            check()
            main.postDelayed(this, WATCH_MS)
        }
    }

    /** Sesi [who] adına alır. Süren başka bir arama varsa yerini yenisi alır; eskisinin stop() çağrısı artık etkisizdir. */
    fun start(who: Any) = onMain {
        val am = audioManager ?: return@onMain
        if (active) {
            owner = who
            return@onMain
        }
        savedAudioMode = am.mode
        savedIsMicrophoneMute = am.isMicrophoneMute
        @Suppress("DEPRECATION")
        savedIsSpeakerphoneOn = am.isSpeakerphoneOn

        am.isMicrophoneMute = false
        focusLost = false
        requestFocus(am)
        am.mode = AudioManager.MODE_IN_COMMUNICATION
        owner = who
        val available = available(am)
        available.minOrNull()?.let { apply(am, it) }
        _routes.value = AudioRoutes(available, available.minOrNull())
        am.registerAudioDeviceCallback(devices, main)
        main.postDelayed(watch, WATCH_MS)
        updateProximity()
    }

    fun stop(who: Any) = onMain {
        val am = audioManager ?: return@onMain
        if (owner !== who) return@onMain
        owner = null
        main.removeCallbacks(watch)
        am.unregisterAudioDeviceCallback(devices)
        abandonFocus(am)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            runCatching { am.clearCommunicationDevice() }
        } else {
            sco(am, false)
        }
        am.mode = savedAudioMode
        am.isMicrophoneMute = savedIsMicrophoneMute
        @Suppress("DEPRECATION")
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) am.isSpeakerphoneOn = savedIsSpeakerphoneOn
        _held.value = false
        _routes.value = AudioRoutes()
        updateProximity()
    }

    fun select(route: AudioRoute) = onMain {
        val am = audioManager ?: return@onMain
        if (!active || route !in _routes.value.available) return@onMain
        apply(am, route)
        _routes.value = _routes.value.copy(current = route)
        updateProximity()
    }

    /** Kullanıcı "devam et" dedi: öteki uygulama sesi geri vermemiş olabilir. */
    fun resume() = onMain {
        val am = audioManager ?: return@onMain
        if (!active) return@onMain
        focusLost = false
        requestFocus(am)
        check()
    }

    /** Ekranda görüntü varken yakınlık algılayıcısı ekranı karartmasın. */
    fun setWatching(watching: Boolean) = onMain {
        onScreen = watching
        updateProximity()
    }

    private fun check() {
        val am = audioManager ?: return
        if (!active) return
        val held = focusLost || am.mode == AudioManager.MODE_IN_CALL
        if (held == _held.value) return
        _held.value = held
        if (!held) {
            if (am.mode != AudioManager.MODE_IN_COMMUNICATION) am.mode = AudioManager.MODE_IN_COMMUNICATION
            requestFocus(am)
            _routes.value.current?.let { apply(am, it) }
        }
    }

    private fun refresh() {
        val am = audioManager ?: return
        if (!active) return
        val old = _routes.value
        val now = available(am)
        val next = nextRoute(old.available, now, old.current)
        if (next != null && next != old.current) apply(am, next)
        _routes.value = AudioRoutes(now, next)
        updateProximity()
    }

    private fun available(am: AudioManager): List<AudioRoute> {
        val found = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            am.availableCommunicationDevices
        } else {
            am.getDevices(AudioManager.GET_DEVICES_OUTPUTS).toList()
        }
        return found.mapNotNull { TYPES[it.type] }.distinct().sorted()
    }

    @Suppress("DEPRECATION")
    private fun apply(am: AudioManager, route: AudioRoute) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val device = am.availableCommunicationDevices.firstOrNull { TYPES[it.type] == route } ?: return
            val done = runCatching { am.setCommunicationDevice(device) }.getOrDefault(false)
            logger.i { "ses yönü $route: $done" }
        } else {
            sco(am, route == AudioRoute.BLUETOOTH)
            am.isSpeakerphoneOn = route == AudioRoute.SPEAKER
        }
    }

    @Suppress("DEPRECATION")
    private fun sco(am: AudioManager, on: Boolean) {
        if (am.isBluetoothScoOn == on) return
        runCatching {
            if (on) am.startBluetoothSco() else am.stopBluetoothSco()
            am.isBluetoothScoOn = on
        }
    }

    private fun updateProximity() {
        val lock = proximity ?: return
        val near = active && !onScreen && _routes.value.current == AudioRoute.EARPIECE
        if (near == lock.isHeld) return
        if (near) lock.acquire(MAX_CALL_MS) else lock.release()
    }

    private fun requestFocus(am: AudioManager) {
        val granted = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val attrs = AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
                .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
                .build()
            val req = focusRequest ?: AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
                .setAudioAttributes(attrs)
                .setAcceptsDelayedFocusGain(true)
                .setOnAudioFocusChangeListener(focusListener, main)
                .build()
                .also { focusRequest = it }
            am.requestAudioFocus(req)
        } else {
            @Suppress("DEPRECATION")
            am.requestAudioFocus(focusListener, AudioManager.STREAM_VOICE_CALL, AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
        }
        logger.i { "requestAudioFocus: $granted" }
    }

    private fun abandonFocus(am: AudioManager) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            focusRequest?.let { am.abandonAudioFocusRequest(it) }
            focusRequest = null
        } else {
            @Suppress("DEPRECATION")
            am.abandonAudioFocus(focusListener)
        }
    }

    private fun onMain(work: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) work() else main.post(work)
    }

    private companion object {
        const val WATCH_MS = 1_000L
        const val MAX_CALL_MS = 6 * 60 * 60 * 1000L

        val TYPES = buildMap {
            put(AudioDeviceInfo.TYPE_BUILTIN_SPEAKER, AudioRoute.SPEAKER)
            put(AudioDeviceInfo.TYPE_BUILTIN_EARPIECE, AudioRoute.EARPIECE)
            put(AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioRoute.WIRED)
            put(AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioRoute.WIRED)
            put(AudioDeviceInfo.TYPE_USB_HEADSET, AudioRoute.WIRED)
            put(AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioRoute.BLUETOOTH)
            put(AudioDeviceInfo.TYPE_BLE_HEADSET, AudioRoute.BLUETOOTH)
        }
    }
}
