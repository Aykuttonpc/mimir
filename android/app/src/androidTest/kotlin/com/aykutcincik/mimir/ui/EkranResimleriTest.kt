package com.aykutcincik.mimir.ui

import android.content.Context
import android.os.ParcelFileDescriptor
import androidx.activity.ComponentActivity
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Chat
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.People
import androidx.compose.material.icons.filled.Person
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.unit.Density
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.crypto.E2ee
import com.aykutcincik.mimir.crypto.SecureStore
import com.aykutcincik.mimir.crypto.StoredMessage
import com.aykutcincik.mimir.crypto.ffi.CryptoMachine
import com.aykutcincik.mimir.crypto.ffi.PeerTrust
import com.aykutcincik.mimir.data.AccessTokens
import com.aykutcincik.mimir.data.MessageDto
import com.aykutcincik.mimir.data.MimirApi
import com.aykutcincik.mimir.realtime.RealtimeClient
import com.aykutcincik.mimir.ui.SahteVeri.Companion.BEN
import com.aykutcincik.mimir.ui.SahteVeri.Companion.BERK
import com.aykutcincik.mimir.ui.SahteVeri.Companion.DM_BERK
import com.aykutcincik.mimir.ui.SahteVeri.Companion.DM_UZUN
import com.aykutcincik.mimir.ui.SahteVeri.Companion.ELIF
import com.aykutcincik.mimir.ui.SahteVeri.Companion.GRUP
import com.aykutcincik.mimir.ui.SahteVeri.Companion.ODA
import com.aykutcincik.mimir.ui.SahteVeri.Companion.UZUN
import com.aykutcincik.mimir.ui.SahteVeri.Companion.UZUN_AD
import com.aykutcincik.mimir.ui.call.RingScreen
import com.aykutcincik.mimir.ui.components.MimirTab
import com.aykutcincik.mimir.ui.components.MimirTabFrame
import com.aykutcincik.mimir.ui.components.SecurityBanner
import com.aykutcincik.mimir.ui.theme.MimirTheme
import com.aykutcincik.mimir.ui.theme.ThemeMode
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.StandardTestDispatcher
import org.junit.After
import org.junit.AfterClass
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.BeforeClass
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Gerçek ekranları uydurma veriyle açıp resmini çeker; açılamayan ekran sınamayı düşürür. */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class EkranResimleriTest {
    // Varsayılan dağıtıcı ağ yanıtını geldiği iş parçacığında sürdürür; durum çizim sırasında değişip ekran yarım kalır.
    @get:Rule val rule = createAndroidComposeRule<ComponentActivity>(effectContext = StandardTestDispatcher())

    private val context: Context = InstrumentationRegistry.getInstrumentation().targetContext
    private val veri = SahteVeri()
    private val sunucu = SahteSunucu(veri::yanitla)

    private val tema = mutableStateOf(ThemeMode.Light)
    private val yazi = mutableFloatStateOf(1f)

    @Before
    fun hazirla() {
        temizle()
        AccessTokens.latest = null
        AccessTokens.renew = null
        Apis.baseUrl = sunucu.adres
    }

    @After
    fun kapat() {
        temizle()
        Apis.baseUrl = MimirApi.DEFAULT_BASE_URL
        sunucu.close()
    }

    private fun temizle() {
        runBlocking { E2ee.close() }
        SecureStore.wipe(context, BEN)
        context.getSharedPreferences("e2ee", Context.MODE_PRIVATE).edit().clear().commit()
    }

    // ───────────── Giriş ─────────────

    @Test
    fun giris() {
        ac { LoginScreen(onLoggedIn = {}, onAccountPending = {}, onGoToRegister = {}) }
        cek("01-giris", buyuk = true)
    }

    @Test
    fun kayit() {
        ac { RegisterScreen(onRegistered = {}, onBackToLogin = {}) }
        cek("02-kayit", buyuk = true)
        yazi.floatValue = 1.5f
        kaydir()
        cekBir("02-kayit-buyuk-alt")
    }

    @Test
    fun onay_bekliyor() {
        ac { PendingScreen(username = "aylin", onBack = {}) }
        cek("03-onay-bekliyor")
    }

    @Test
    fun eposta_gonderildi() {
        ac { EmailSentScreen(email = "aylin@ornek.test", onBackToLogin = {}) }
        cek("04-eposta-gonderildi")
    }

    @Test
    fun surum_gerekli() {
        ac { ForceUpdateScreen(currentVersion = "1.4.0", minVersion = "1.5.0", downloadUrl = "https://ornek.test/mimir.apk") }
        cek("05-surum-gerekli")
    }

    // ───────────── Sekmeler ─────────────

    @Test
    fun sohbet_listesi() {
        ac {
            Sekmede("Messages") {
                ChatListScreen(accessToken = ANAHTAR, onOpenChat = { _, _, _ -> }, onNewChat = {})
            }
        }
        bekle("Tez gecesi")
        cek("10-sohbetler", buyuk = true)
    }

    @Test
    fun sohbet_listesi_yeni_cihaz_seridiyle() {
        ac {
            Sekmede("Messages") {
                SecurityBanner(
                    text = "Hesabında onayını bekleyen bir cihaz var. O cihaz senin mesajlarını şimdilik alamıyor.", action = "İncele", onClick = {},
                )
                ChatListScreen(accessToken = ANAHTAR, onOpenChat = { _, _, _ -> }, onNewChat = {})
            }
        }
        bekle("Tez gecesi")
        cek("11-sohbetler-serit", buyuk = true)
    }

    @Test
    fun sohbet_listesi_bos() {
        veri.bos = true
        ac {
            Sekmede("Messages") {
                ChatListScreen(accessToken = ANAHTAR, onOpenChat = { _, _, _ -> }, onNewChat = {})
            }
        }
        bekle("Henüz sohbet yok")
        cek("12-sohbetler-bos")
    }

    @Test
    fun arkadaslar() {
        ac {
            Sekmede("Friends") {
                FriendsScreen(accessToken = ANAHTAR, onAddFriend = {}, onOpenChat = { _, _ -> }, onNewGroup = {})
            }
        }
        bekle("@berk")
        cek("13-arkadaslar", buyuk = true)
    }

    @Test
    fun arkadaslar_bos() {
        veri.bos = true
        ac {
            Sekmede("Friends") {
                FriendsScreen(accessToken = ANAHTAR, onAddFriend = {}, onOpenChat = { _, _ -> }, onNewGroup = {})
            }
        }
        bekle("Henüz arkadaşın yok")
        cek("14-arkadaslar-bos")
    }

    @Test
    fun istekler() {
        ac { Sekmede("Requests") { FriendRequestsScreen(accessToken = ANAHTAR) } }
        bekle("@mert")
        cek("15-istekler", buyuk = true)
    }

    @Test
    fun istekler_bos() {
        veri.bos = true
        ac { Sekmede("Requests") { FriendRequestsScreen(accessToken = ANAHTAR) } }
        bekle("Bekleyen istek yok.")
        cek("16-istekler-bos")
    }

    @Test
    fun profil() {
        ac {
            Sekmede("Profile") {
                ProfileTab(
                    accessToken = ANAHTAR, isAdmin = true, onChangePassword = {}, onDeleteAccount = {}, onOpenDevices = {}, onOpenStory = {},
                    onOpenAdmin = {}, onLogout = {},
                )
            }
        }
        bekle("@aylin")
        cek("17-profil", buyuk = true)
        kaydir()
        cek("18-profil-alt")
    }

    // ───────────── Sohbet ─────────────

    @Test
    fun birebir_sohbet() {
        oturumAc(BERK to listOf("telefon" to CryptoMachine.create(BERK)))
        yaz(
            DM_BERK,
            BERK to "Selam, müsait misin?",
            BEN to "Evet, söyle",
            BERK to "Dün konuştuğumuz planı biraz değiştirdim. İlk bölüm aynı kaldı, ikinci bölümde kaynakları yeniden sıraladım; bakıp ne düşündüğünü yazar mısın?",
            BEN to "Tamam, akşam okuyup not düşerim. Kaynakların bağlantısı: https://ornek.test/belgeler/cok-uzun-bir-adres/ikinci-bolum",
            BERK to "👍",
            BEN to "Akşam arayayım mı?",
            duzenlenen = 3,
        )
        sohbetAc(DM_BERK, "berk", grup = false)
        cek("20-sohbet", buyuk = true)
    }

    @Test
    fun uzun_adli_sohbet() {
        oturumAc(UZUN to listOf("telefon" to CryptoMachine.create(UZUN)))
        yaz(DM_UZUN, UZUN to "Dosyayı şimdi gönderiyorum", BEN to "Bekliyorum")
        sohbetAc(DM_UZUN, UZUN_AD, grup = false)
        cek("21-sohbet-uzun-ad", buyuk = true)
    }

    @Test
    fun guvenlik_kodu_degismis_sohbet() {
        oturumAc(BERK to listOf("telefon" to CryptoMachine.create(BERK)))
        runBlocking { E2ee.trustOf(BERK) }
        veri.cihazlar[BERK] = listOf("yeni telefon" to CryptoMachine.create(BERK))
        assertEquals(PeerTrust.IDENTITY_CHANGED, runBlocking { E2ee.security(BERK) }.trust)
        yaz(DM_BERK, BERK to "Selam, müsait misin?", BEN to "Evet, söyle")
        sohbetAc(DM_BERK, "berk", grup = false, kilitli = false)
        bekle("güvenlik kodu değişti")
        cek("22-sohbet-guvenlik-seridi", buyuk = true)
    }

    @Test
    fun grup_sohbeti() {
        oturumAc()
        yaz(
            GRUP,
            BERK to "Cumartesi kim geliyor?",
            UZUN to "Ben gelirim ama biraz geç kalabilirim",
            BEN to "Ben de varım",
            ELIF to "Yer ayırtayım mı?",
        )
        sohbetAc(GRUP, "Eskişehir'deki eski dostlar buluşması", grup = true)
        cek("23-grup-sohbeti", buyuk = true)
    }

    @Test
    fun pomodoro_sohbeti() {
        oturumAc()
        yaz(ODA, ELIF to "Başlıyorum", BEN to "25 dakika daha")
        sohbetAc(ODA, "Tez gecesi", grup = true)
        cek("24-pomodoro-sohbeti")
    }

    // ───────────── Grup ─────────────

    @Test
    fun grup_kur() {
        ac { CreateGroupScreen(accessToken = ANAHTAR, onBack = {}, onCreated = { _, _, _ -> }) }
        bekle("@berk")
        cek("30-grup-uye-sec")
        rule.onNodeWithText("@berk").performClick()
        bekle("Üye seç (1)")
        rule.onNodeWithText("@$UZUN_AD").performClick()
        bekle("Üye seç (2)")
        cek("31-grup-uye-secili", buyuk = true)
        rule.onNodeWithContentDescription("İleri").performClick()
        bekle("Pomodoro grubu")
        rule.onNode(hasSetTextAction()).performTextInput("Tez gecesi")
        bekle(hasContentDescription("Grubu oluştur"))
        rule.runOnUiThread {
            val pencere = rule.activity.window
            WindowCompat.getInsetsController(pencere, pencere.decorView).hide(WindowInsetsCompat.Type.ime())
        }
        cek("32-grup-adi", buyuk = true)
    }

    @Test
    fun grup_ayrintisi() {
        ac { GroupDetailScreen(accessToken = ANAHTAR, currentUserId = BEN, conversationId = GRUP, onBack = {}, onLeft = {}) }
        bekle("Üyeler")
        cek("33-grup-ayrintisi", buyuk = true)
    }

    @Test
    fun pomodoro_ayrintisi() {
        ac { GroupDetailScreen(accessToken = ANAHTAR, currentUserId = BEN, conversationId = ODA, onBack = {}, onLeft = {}) }
        bekle("Üyeler")
        cek("34-pomodoro-ayrintisi")
    }

    // ───────────── Hesap ve yönetim ─────────────

    @Test
    fun cihazlarim() {
        oturumAc()
        veri.cihazlar[BEN] = listOf("cihaz-k7m2qx" to CryptoMachine.create(BEN))
        ac { SecurityScreen(userId = BEN, username = null, onBack = {}) }
        bekle("Bu cihaz")
        cek("40-cihazlarim", buyuk = true)
    }

    @Test
    fun kisinin_guvenlik_kodu() {
        val ilk = "cihaz-a4t9wz" to CryptoMachine.create(BERK)
        oturumAc(BERK to listOf(ilk))
        runBlocking { E2ee.trustOf(BERK) }
        veri.cihazlar[BERK] = listOf(ilk, "cihaz-h3n8pc" to CryptoMachine.create(BERK))
        ac { SecurityScreen(userId = BERK, username = "berk", onBack = {}) }
        bekle("Bu cihazlara güven")
        cek("41-guvenlik-kodu", buyuk = true)
    }

    @Test
    fun yonetim() {
        ac { AdminScreen(accessToken = ANAHTAR, onBack = {}) }
        bekle("Davetlerim (3)")
        cek("42-yonetim", buyuk = true)
        kaydir()
        cek("43-yonetim-alt")
    }

    @Test
    fun arkadas_ekle() {
        ac { AddFriendScreen(accessToken = ANAHTAR, onBack = {}, onRequestSent = {}) }
        cek("44-arkadas-ekle", buyuk = true)
        rule.onNodeWithText("QR göster").performClick()
        bekle("Kod tek kullanımlık")
        cek("45-arkadas-ekle-qr")
    }

    @Test
    fun sifre_degistir() {
        ac { ChangePasswordScreen(accessToken = ANAHTAR, onBack = {}, onSuccessRequireRelogin = {}) }
        cek("46-sifre-degistir")
    }

    @Test
    fun hesabi_sil() {
        ac { DeleteAccountScreen(accessToken = ANAHTAR, onBack = {}, onDeleted = {}) }
        cek("48-hesabi-sil")
    }

    // ───────────── Gelen arama ─────────────

    @Test
    fun gelen_arama() {
        val secilen = ArrayList<String>()
        ac { RingScreen(caller = "berk", inCall = false, onDecline = { secilen += "ret" }, onAnswer = { secilen += "aç" }) }
        bekle("berk seni arıyor")
        cek("47-gelen-arama", buyuk = true)
        rule.onNodeWithText("Reddet").performClick()
        rule.onNodeWithText("Aç").performClick()
        assertEquals(listOf("ret", "aç"), secilen)
    }

    // ───────────── Araçlar ─────────────

    private fun oturumAc(vararg cihazlar: Pair<String, List<Pair<String, CryptoMachine>>>) {
        veri.cihazlar.putAll(cihazlar)
        assertTrue("şifreleme açılamadı", runBlocking { E2ee.sync(context, ANAHTAR, BEN) })
    }

    private fun yaz(sohbet: String, vararg mesajlar: Pair<String, String>, duzenlenen: Int? = null) {
        val depo = checkNotNull(E2ee.storeOf(BEN))
        mesajlar.forEachIndexed { i, (kimden, metin) ->
            val mesaj = MessageDto(
                id = SahteVeri.kimlik(1_000 + i), conversationId = sohbet, senderId = kimden, content = metin,
                createdAt = SahteVeri.once(60L - i), editedAt = if (i == duzenlenen) SahteVeri.once(5) else null,
            )
            depo.messages.insert(StoredMessage(mesaj, false, 1_000L + i), depo)
        }
    }

    private fun sohbetAc(sohbet: String, ad: String, grup: Boolean, kilitli: Boolean = !grup) {
        val baglanti = RealtimeClient(ANAHTAR)
        ac {
            ChatScreen(
                accessToken = ANAHTAR, currentUserId = BEN, conversationId = sohbet, displayName = ad, isGroup = grup,
                realtime = baglanti, onBack = {}, onOpenGroupDetail = {}, onStartCall = {}, onOpenSecurity = {},
                onOpenRoom = { _, _, _ -> },
            )
        }
        // Gerçek bağlantı kurulmaz; ekran bağlanmış hâliyle görünsün diye olay elle verilir.
        val akis = olaylar(baglanti)
        rule.waitUntil(BEKLEME_MS) { akis.subscriptionCount.value > 0 }
        akis.tryEmit(RealtimeClient.RealtimeEvent.Connected)
        bekle(if (grup) "uçtan uca şifreli değil · " else if (ad == "berk") "çevrimiçi" else " dk önce")
        if (kilitli) bekle(hasContentDescription("Uçtan uca şifreli", substring = true))
    }

    @Suppress("UNCHECKED_CAST")
    private fun olaylar(baglanti: RealtimeClient) =
        RealtimeClient::class.java.getDeclaredField("_events").apply { isAccessible = true }.get(baglanti)
            as MutableSharedFlow<RealtimeClient.RealtimeEvent>

    private fun ac(ekran: @Composable () -> Unit) {
        rule.runOnUiThread { rule.activity.enableEdgeToEdge() }
        rule.setContent {
            MimirTheme(themeMode = tema.value) {
                val yogunluk = LocalDensity.current.density
                CompositionLocalProvider(LocalDensity provides Density(yogunluk, yazi.floatValue)) {
                    Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) { ekran() }
                }
            }
        }
    }

    /** Çerçeve uygulamadakinin kendisidir; boşluk hatası resimde de görünür. */
    @Composable
    private fun Sekmede(secili: String, icerik: @Composable () -> Unit) {
        val sekmeler = listOf(
            MimirTab("Messages", "Mesajlar", Icons.AutoMirrored.Filled.Chat),
            MimirTab("Friends", "Arkadaşlar", Icons.Filled.People),
            MimirTab("Requests", "İstekler", Icons.Filled.Notifications, badge = 2),
            MimirTab("Profile", "Profilim", Icons.Filled.Person),
        )
        MimirTabFrame(tabs = sekmeler, selectedKey = secili, onSelect = {}) { icerik() }
    }

    private fun bekle(metin: String) = bekle(hasText(metin, substring = true))

    private fun bekle(aranan: SemanticsMatcher) = sureyle(aranan.description) {
        rule.onAllNodes(aranan).fetchSemanticsNodes().isNotEmpty()
    }

    /** Süre dolarsa o anki ekranı da kaydeder; nedeni yalnızca orada görülür. */
    private fun sureyle(ne: String, kosul: () -> Boolean) = try {
        rule.waitUntil(BEKLEME_MS, kosul)
    } catch (e: ComposeTimeoutException) {
        kabuk("screencap -p $KLASOR/hata-${System.currentTimeMillis()}.png")
        throw AssertionError("Beklenen gelmedi: $ne", e)
    }

    /** Sistem penceresi ekranı örtüyorsa kapatmayı dener, kapanmıyorsa sınamayı düşürür. */
    private fun odakBekle(ad: String) {
        if (odakGeldi()) return
        kabuk(PENCERELERI_KAPAT)
        if (odakGeldi()) return
        kabuk("am force-stop com.google.android.apps.nexuslauncher")
        if (odakGeldi()) return
        fail("$ad: ekranı başka bir pencere örtüyor: ${odaktaki()}")
    }

    private fun odakGeldi(): Boolean {
        repeat(30) {
            if (odakta()) return true
            Thread.sleep(100)
        }
        return odakta()
    }

    private fun odakta(): Boolean = rule.runOnUiThread { rule.activity.hasWindowFocus() }

    private fun odaktaki(): String =
        kabuk("dumpsys window").lineSequence().firstOrNull { "mCurrentFocus" in it }?.trim() ?: "bilinmiyor"

    private fun kaydir() {
        rule.waitForIdle()
        repeat(3) { rule.onRoot().performTouchInput { swipeUp(startY = height * 0.7f, endY = height * 0.2f) } }
    }

    private fun cek(ad: String, buyuk: Boolean = false) {
        for (kip in listOf(ThemeMode.Light, ThemeMode.Dark)) {
            tema.value = kip
            yazi.floatValue = 1f
            val ek = if (kip == ThemeMode.Light) "acik" else "koyu"
            cekBir("$ad-$ek")
            if (buyuk) {
                yazi.floatValue = 1.5f
                cekBir("$ad-$ek-buyuk")
            }
        }
        yazi.floatValue = 1f
    }

    private fun cekBir(ad: String) {
        // Dönen gösterge kaybolmadan çekilirse ekran yarım yüklenmiş görünür.
        sureyle("$ad: yükleme göstergesi kaybolmadı") {
            rule.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.ProgressBarRangeInfo))
                .fetchSemanticsNodes().isEmpty()
        }
        rule.waitForIdle()
        // Sıralı belirme gecikmeleri sınama saatinde ilerlemez; elle ilerletilir.
        rule.mainClock.advanceTimeBy(1_000)
        rule.waitForIdle()
        odakBekle(ad)
        Thread.sleep(400)
        kabuk("screencap -p $KLASOR/$ad.png")
        assertTrue("$ad çekilirken başka bir pencere açıldı: ${odaktaki()}", odakta())
        val boyut = kabuk("stat -c %s $KLASOR/$ad.png").trim().toLongOrNull() ?: 0
        assertTrue("$ad çekilemedi", boyut > 1_000)
    }

    companion object {
        private const val ANAHTAR = "sahte"
        private const val BEKLEME_MS = 15_000L

        // Kabuğun klasörü: uygulama sınamadan sonra silinse de resimler kalır.
        private const val KLASOR = "/data/local/tmp/android-ekran"

        private const val PENCERELERI_KAPAT = "am broadcast -a android.intent.action.CLOSE_SYSTEM_DIALOGS"

        @BeforeClass
        @JvmStatic
        fun klasoruAc() {
            kabuk("rm -rf $KLASOR")
            kabuk("mkdir -p $KLASOR")
            // Sistem bu ayarı ancak yapılandırma değişince okur; gece kipi bunun için açılıp eski hâline alınır.
            kabuk("settings put global hide_error_dialogs 1")
            val gece = kabuk("cmd uimode night").substringAfter(':').trim().ifEmpty { "no" }
            kabuk("cmd uimode night ${if (gece == "yes") "no" else "yes"}")
            kabuk("cmd uimode night $gece")
            kabuk(PENCERELERI_KAPAT)
        }

        @AfterClass
        @JvmStatic
        fun ayariGeriAl() {
            kabuk("settings delete global hide_error_dialogs")
        }

        private fun kabuk(komut: String): String {
            val cikti = InstrumentationRegistry.getInstrumentation().uiAutomation.executeShellCommand(komut)
            return ParcelFileDescriptor.AutoCloseInputStream(cikti).use { it.readBytes().toString(Charsets.UTF_8) }
        }
    }
}
