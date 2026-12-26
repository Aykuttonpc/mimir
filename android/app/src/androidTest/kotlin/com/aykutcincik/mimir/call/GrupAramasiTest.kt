package com.aykutcincik.mimir.call

import android.Manifest
import android.content.Context
import android.os.SystemClock
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.aykutcincik.mimir.call.group.GroupCallEngine
import com.aykutcincik.mimir.call.group.PeerMedia
import com.aykutcincik.mimir.crypto.ffi.CallCore
import com.aykutcincik.mimir.crypto.ffi.PeerStatus
import com.aykutcincik.mimir.crypto.ffi.PeerView
import com.aykutcincik.mimir.crypto.ffi.Source
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.webrtc.VideoTrack
import java.util.concurrent.CopyOnWriteArrayList

/** Gerçek WebRTC ve gerçek çekirdekle iki uygulama aynı aramada; görüntü sahte, sunucu bellekte. */
@RunWith(AndroidJUnit4::class)
class GrupAramasiTest {
    private val araclar = InstrumentationRegistry.getInstrumentation()
    private val context: Context = araclar.targetContext
    private val kisiler = ArrayList<Kisi>()

    private inner class Kisi(ad: String, arama: SahteArama) {
        private val fabrika = CallDevices.factory(context)
        val kamera = SahteGoruntu(fabrika, 640, 360, KAMERA)
        val ekran = SahteGoruntu(fabrika, 1280, 720, EKRAN)
        val retler = CopyOnWriteArrayList<String>()

        @OptIn(ExperimentalCoroutinesApi::class)
        val motor = GroupCallEngine(
            server = arama.sunucu(ad),
            media = PeerMedia(fabrika, { emptyList() }, kamera, ekran),
            newCore = { oturum, sessiz -> CallCore(oturum, true, sessiz) },
            scope = CoroutineScope(SupervisorJob() + Dispatchers.Default.limitedParallelism(1)),
            now = SystemClock::elapsedRealtime,
        )

        init {
            motor.onRefused = { kaynak: Source, kod: String -> retler += "$kaynak $kod" }
            arama.ekle(ad, motor)
            kisiler += this
        }

        val karsi: PeerView? get() = motor.state.value.view?.peers?.singleOrNull()
        val bagli: Boolean get() = karsi?.status == PeerStatus.CONNECTED

        fun goruntu(kaynak: Source): VideoTrack? = motor.state.value.run {
            val video = videos[karsi?.session] ?: return null
            if (kaynak == Source.CAMERA) video.camera else video.screen
        }
    }

    @Before
    fun izin() = araclar.uiAutomation.grantRuntimePermission(context.packageName, Manifest.permission.RECORD_AUDIO)

    @After
    fun kapat() {
        kisiler.forEach { it.motor.leave() }
        bekle("aramalar kapanmadı") { kisiler.all { it.motor.state.value.ended } }
    }

    @Test
    fun kamera_ve_ekran_dogru_hattan_gelir() {
        val arama = SahteArama()
        val ali = Kisi("ali", arama)
        val berk = Kisi("berk", arama)
        ali.motor.start()
        berk.motor.start()
        bekle("bağlantı kurulmadı") { ali.bagli && berk.bagli }
        assertNull("kamera istenmeden açıldı", ali.kamera.track.value)

        ali.motor.setCamera(true)
        bekle("kamera açık görünmedi") { berk.karsi?.camera == true }
        val kamera = izle(berk, Source.CAMERA, KAMERA)
        assertTrue("kamera istenenden büyük: ${kamera.en}", kamera.en in 1..640)

        ali.motor.setScreen(true)
        bekle("ekran açık görünmedi") { berk.karsi?.screen == true }
        val ekran = izle(berk, Source.SCREEN, EKRAN)
        assertEquals("ekranın çözünürlüğü düştü", 1280 to 720, ekran.en to ekran.boy)

        berk.motor.setScreen(true)
        bekle("ikinci ekran reddedilmedi") { berk.retler.contains("SCREEN screen_busy") }
        assertNull("reddedilen ekran yakalandı", berk.ekran.track.value)

        ali.motor.setCamera(false)
        bekle("kamera kapanmadı") { berk.karsi?.camera == false && ali.kamera.track.value == null }
        Thread.sleep(1_000)
        val son = kamera.kare.get()
        Thread.sleep(1_500)
        assertEquals("kapalı kameradan kare geldi", son, kamera.kare.get())

        ali.motor.leave()
        bekle("ayrılan kişi listede kaldı") { berk.motor.state.value.view?.peers?.isEmpty() == true }
        assertNull("ayrılınca ekran paylaşımı sürdü", ali.ekran.track.value)
        assertFalse(berk.motor.state.value.ended)
    }

    @Test
    fun ag_degisince_goruntu_geri_gelir() {
        val arama = SahteArama()
        val ali = Kisi("ali", arama)
        val berk = Kisi("berk", arama)
        ali.motor.start()
        berk.motor.start()
        bekle("bağlantı kurulmadı") { ali.bagli && berk.bagli }
        ali.motor.setCamera(true)
        izle(berk, Source.CAMERA, KAMERA)
        val eski = berk.karsi?.link

        ali.motor.networkChanged()
        bekle("yeni bağlantı kurulmadı") { ali.bagli && berk.bagli && berk.karsi?.link != eski }
        izle(berk, Source.CAMERA, KAMERA)
    }

    @Test
    fun parmak_izi_degistirilen_arama_baglanmaz() {
        val iz = Regex("(a=fingerprint:sha-256 )([0-9A-F]{2})", RegexOption.IGNORE_CASE)
        var bozulan = 0
        val arama = SahteArama { govde ->
            iz.replace(govde) {
                bozulan++
                it.groupValues[1] + if (it.groupValues[2] == "00") "01" else "00"
            }
        }
        val ali = Kisi("ali", arama)
        val berk = Kisi("berk", arama)
        ali.motor.start()
        berk.motor.start()
        val son = SystemClock.elapsedRealtime() + 12_000
        while (SystemClock.elapsedRealtime() < son) {
            assertFalse("araya giren biriyle bağlantı kuruldu", ali.bagli || berk.bagli)
            Thread.sleep(50)
        }
        assertTrue("hiç parmak izi bozulmadı", bozulan >= 2)
    }

    private fun izle(kisi: Kisi, kaynak: Source, parlaklik: Int): Izleyici {
        val izleyici = Izleyici()
        bekle("$kaynak kanalı gelmedi") { kisi.goruntu(kaynak) != null }
        kisi.goruntu(kaynak)!!.addSink(izleyici)
        bekle("$kaynak görüntüsü gelmedi") { izleyici.kare.get() >= 5 && izleyici.parlaklik in parlaklik - 12..parlaklik + 12 }
        return izleyici
    }

    private fun bekle(neden: String, kosul: () -> Boolean) {
        val son = SystemClock.elapsedRealtime() + 45_000
        while (!kosul()) {
            if (SystemClock.elapsedRealtime() > son) throw AssertionError("$neden: ${kisiler.map { it.motor.state.value }}")
            Thread.sleep(50)
        }
    }

    private companion object {
        const val KAMERA = 200
        const val EKRAN = 70
    }
}
