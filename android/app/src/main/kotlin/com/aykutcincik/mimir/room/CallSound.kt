package com.aykutcincik.mimir.room

import android.content.Context
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.os.Build
import com.aykutcincik.mimir.call.webrtc.audio.CallAudioManager

/** Grup araması çalışırken dinlenir: kulaklık varsa ondan, yoksa hoparlörden çalar. */
class CallSound(context: Context) {
    private val calls = CallAudioManager(context)
    private val audio = context.getSystemService(AudioManager::class.java)

    fun start() {
        calls.start()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val headset = audio?.availableCommunicationDevices?.firstOrNull { it.type in HEADSETS }
            if (headset != null) audio?.setCommunicationDevice(headset) else calls.setSpeakerphone(true)
        } else {
            val headset = audio?.getDevices(AudioManager.GET_DEVICES_OUTPUTS)?.any { it.type in HEADSETS } == true
            calls.setSpeakerphone(!headset)
        }
    }

    fun stop() = calls.stop()

    private companion object {
        val HEADSETS = setOf(
            AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
            AudioDeviceInfo.TYPE_USB_HEADSET, AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET,
        )
    }
}
