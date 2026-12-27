package com.aykutcincik.mimir.call

import android.Manifest
import android.app.Notification
import android.app.NotificationManager
import android.content.Context
import android.graphics.Color
import android.os.SystemClock
import android.view.ViewGroup
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.aykutcincik.mimir.MainActivity
import com.aykutcincik.mimir.push.Notifications
import com.aykutcincik.mimir.ui.call.VideoTexture
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/** Aramanın yalnızca gerçek Android'de görülebilen yanları: çizim ve ön plan servisi. */
@RunWith(AndroidJUnit4::class)
class AramaEkraniTest {
    private val araclar = InstrumentationRegistry.getInstrumentation()
    private val context: Context = araclar.targetContext

    @Before
    fun izin() {
        for (izin in listOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.POST_NOTIFICATIONS)) {
            araclar.uiAutomation.grantRuntimePermission(context.packageName, izin)
        }
    }

    @Test
    fun goruntu_cizilir_ve_pencere_gidip_gelince_surer() {
        val fabrika = CallDevices.factory(context)
        val kaynak = SahteGoruntu(fabrika, 640, 360, 200)
        runBlocking { assertTrue(kaynak.start()) }
        ActivityScenario.launch(MainActivity::class.java).use { sahne ->
            lateinit var resim: VideoTexture
            var boy = 0 to 0
            sahne.onActivity {
                resim = VideoTexture(it, fabrika.eglBaseContext)
                resim.onFrameSize = { en, yukseklik -> boy = en to yukseklik }
                it.setContentView(resim)
                resim.track = kaynak.track.value
            }
            bekle("görüntü çizilmedi") { parlak(resim) }
            assertEquals(640 to 360, boy)

            sahne.onActivity {
                val kap = resim.parent as ViewGroup
                kap.removeView(resim)
                kap.addView(resim)
            }
            Thread.sleep(500)
            bekle("yüzey yenilenince görüntü durdu") { parlak(resim) }
            sahne.onActivity {
                resim.release()
                (resim.parent as ViewGroup).removeView(resim)
            }
        }
        kaynak.stop()
    }

    @Test
    fun arama_bildirimi_servisle_acilir_ve_kapanir() {
        ActivityScenario.launch(MainActivity::class.java).use {
            // Uygulama açılışta kendi durumunu bir kez bildirir; sınamanınki ondan sonra gelsin.
            Thread.sleep(2_000)
            araclar.runOnMainSync { CallService.show(context, Ongoing("Ekip", true, muted = true)) }
            bekle("bildirim çıkmadı") { bildirim() != null }
            val acik = bildirim()!!
            assertTrue("servis öne geçmedi", acik.flags and Notification.FLAG_FOREGROUND_SERVICE != 0)
            assertEquals("Ekip", acik.extras.getCharSequence(Notification.EXTRA_TITLE).toString())
            assertEquals("Aramadasın, mikrofonun kapalı", acik.extras.getCharSequence(Notification.EXTRA_TEXT).toString())
            assertEquals("Aramadan ayrıl", acik.actions.single().title.toString())

            araclar.runOnMainSync { CallService.show(context, null) }
            bekle("bildirim kapanmadı") { bildirim() == null }
        }
    }

    @Test
    fun gelen_arama_bildirimi_acilir_reddedilir_ve_kalkar() {
        val arayan = RingingCall("sohbet", "ali", "ali", 1)
        Notifications.showIncomingCall(context, arayan)
        bekle("gelen arama bildirimi çıkmadı") { bildirim() != null }
        val gelen = bildirim()!!
        assertEquals("ali seni arıyor", gelen.extras.getCharSequence(Notification.EXTRA_TITLE).toString())
        assertEquals(listOf("Reddet", "Aç"), gelen.actions.map { it.title.toString() })
        assertNotNull("kilitli telefonda ekran açılmaz", gelen.fullScreenIntent)
        assertTrue("zil tek kez çalar", gelen.flags and Notification.FLAG_INSISTENT != 0)

        gelen.actions.first().actionIntent.send()
        bekle("reddedilince bildirim kalkmadı") { bildirim() == null }
    }

    private fun bildirim(): Notification? = context.getSystemService(NotificationManager::class.java)
        .activeNotifications.firstOrNull { it.notification.category == Notification.CATEGORY_CALL }?.notification

    private fun parlak(resim: VideoTexture): Boolean {
        var sonuc = false
        araclar.runOnMainSync {
            val kopya = resim.bitmap ?: return@runOnMainSync
            sonuc = Color.red(kopya.getPixel(kopya.width / 2, kopya.height / 2)) > 170
            kopya.recycle()
        }
        return sonuc
    }

    private fun bekle(neden: String, kosul: () -> Boolean) {
        val son = SystemClock.elapsedRealtime() + 20_000
        while (!kosul()) {
            if (SystemClock.elapsedRealtime() > son) throw AssertionError(neden)
            Thread.sleep(100)
        }
    }
}
