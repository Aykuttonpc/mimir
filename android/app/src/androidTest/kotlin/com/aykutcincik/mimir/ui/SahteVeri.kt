package com.aykutcincik.mimir.ui

import com.aykutcincik.mimir.crypto.ffi.CryptoMachine
import org.json.JSONArray
import org.json.JSONObject
import java.time.Instant
import java.time.temporal.ChronoUnit

/** Ekranların isteyeceği uydurma veri. [bos] açıkken listeler boş döner. */
internal class SahteVeri {
    @Volatile var bos = false

    /** Kişinin rehberdeki cihazları; kimliğinin değişmesi bu liste değiştirilerek canlandırılır. */
    val cihazlar = HashMap<String, List<Pair<String, CryptoMachine>>>()
    @Volatile private var buCihaz: JSONObject? = null

    fun yanitla(istek: SahteSunucu.Istek): String? {
        val yol = istek.yol
        if (istek.yontem != "GET") {
            return when {
                yol == "api/keys/devices" -> kaydet(JSONObject(istek.govde)).toString()
                yol == "api/friends/codes" -> json(
                    "code" to "ORNEK-KOD", "url" to "https://ornek.test/k/ORNEK-KOD", "kind" to "Qr", "expiresAt" to once(-10),
                ).toString()
                yol.startsWith("api/") -> "{}"
                else -> null
            }
        }
        return when {
            yol == "api/me" -> json(
                "id" to BEN, "username" to "aylin", "email" to "aylin@ornek.test", "status" to "Active", "isAdmin" to true,
                "friendKey" to "K7QX2M9TRV4B", "createdAt" to once(90_000), "shareLastSeen" to true, "shareReadReceipts" to false,
            ).toString()
            yol == "api/friends" -> liste(arkadaslar)
            yol == "api/friends/requests/pending" -> liste(istekler)
            yol == "api/conversations" -> liste(sohbetler)
            yol.startsWith("api/conversations/") -> ayrintilar[yol.substringAfterLast('/')]?.toString()
            yol == "api/messages/pending" -> "[]"
            yol == "api/admin/users/pending" -> liste(bekleyenler)
            yol == "api/admin/invitations" -> liste(davetler)
            yol.startsWith("api/keys/users/") -> rehber(yol.split('/')[3])
            else -> null
        }
    }

    private fun kaydet(istek: JSONObject): JSONObject {
        buCihaz = json(
            "deviceId" to kimlik(900), "userId" to BEN, "curve25519" to istek.getString("curve25519"),
            "ed25519" to istek.getString("ed25519"), "label" to istek.getString("label"),
            "signature" to istek.getString("signature"),
        )
        return json(
            "deviceId" to kimlik(900), "curve25519" to istek.getString("curve25519"),
            "ed25519" to istek.getString("ed25519"), "oneTimeKeyCount" to 1_000, "hasFallbackKey" to true,
        )
    }

    private fun rehber(kisi: String): String {
        val dizi = JSONArray()
        if (kisi == BEN) buCihaz?.let(dizi::put)
        cihazlar[kisi].orEmpty().forEachIndexed { i, (ad, makine) ->
            val anahtar = makine.identityKeys()
            dizi.put(
                json(
                    "deviceId" to kimlik(910 + i), "userId" to kisi, "curve25519" to anahtar.curve25519,
                    "ed25519" to anahtar.ed25519, "label" to ad, "signature" to makine.registrationSignature(),
                ),
            )
        }
        return dizi.toString()
    }

    private fun liste(satirlar: List<JSONObject>) = if (bos) "[]" else JSONArray(satirlar).toString()

    private val arkadaslar = listOf(
        arkadas(BERK, "berk", true, 0),
        arkadas(UZUN, UZUN_AD, false, 12),
        arkadas(ELIF, "elif", true, 0),
        arkadas(CAN, "can_yilmaz", false, 60 * 26),
        arkadas(DENIZ, "deniz", false, 60 * 24 * 40),
    )

    private val istekler = listOf(
        istek(1, "Incoming", "mert"), istek(2, "Incoming", UZUN_AD), istek(3, "Outgoing", "zeynep"),
    )

    private val sohbetler = listOf(
        sohbet(DM_BERK, "Dm", null, BERK, "berk", 2, "Akşam arayayım mı?", 3, false, 2, false),
        sohbet(ODA, "Group", "Tez gecesi", null, null, 4, "25 dakika daha", 18, true, 0, true),
        sohbet(DM_UZUN, "Dm", null, UZUN, UZUN_AD, 2, "Dosyayı şimdi gönderiyorum, gelince bakıp bana haber verir misin?", 55, false, 128, false),
        sohbet(GRUP, "Group", "Eskişehir'deki eski dostlar buluşması", null, null, 5, "Cumartesi kim geliyor?", 60 * 5, false, 0, false),
        sohbet(kimlik(24), "Dm", null, CAN, "can_yilmaz", 2, null, 60 * 48, false, 0, false),
    )

    private val ayrintilar = mapOf(
        DM_BERK to ayrinti(DM_BERK, "Dm", null, false, BEN to "aylin", BERK to "berk"),
        DM_UZUN to ayrinti(DM_UZUN, "Dm", null, false, BEN to "aylin", UZUN to UZUN_AD),
        ODA to ayrinti(ODA, "Group", "Tez gecesi", true, BEN to "aylin", BERK to "berk", ELIF to "elif", DENIZ to "deniz"),
        GRUP to ayrinti(
            GRUP, "Group", "Eskişehir'deki eski dostlar buluşması", false,
            BEN to "aylin", BERK to "berk", ELIF to "elif", UZUN to UZUN_AD, CAN to "can_yilmaz",
        ),
    )

    private val bekleyenler = listOf(
        json("id" to kimlik(31), "username" to "mert", "email" to "mert@ornek.test", "createdAt" to once(40)),
        json("id" to kimlik(32), "username" to UZUN_AD, "email" to "$UZUN_AD@ornek.test", "createdAt" to once(400)),
    )

    private val davetler = listOf(
        davet(41, "Kuzenim", "Active", null), davet(42, null, "Used", "deniz"), davet(43, "Eski iş arkadaşı", "Expired", null),
    )

    private fun arkadas(id: String, ad: String, acik: Boolean, dakika: Long) = json(
        "userId" to id, "username" to ad, "friendsSince" to once(100_000), "isOnline" to acik, "lastSeenAt" to once(dakika),
    )

    private fun istek(no: Int, yon: String, ad: String) = json(
        "id" to kimlik(50 + no), "otherUserId" to kimlik(60 + no), "otherUsername" to ad, "direction" to yon,
        "status" to "Pending", "createdAt" to once(no * 30L),
    )

    private fun sohbet(
        id: String, tur: String, ad: String?, kisi: String?, kisiAdi: String?, uye: Int, son: String?,
        dakika: Long, benden: Boolean, okunmamis: Int, pomodoro: Boolean,
    ) = json(
        "id" to id, "type" to tur, "name" to ad, "otherUserId" to kisi, "otherUsername" to kisiAdi, "memberCount" to uye,
        "lastMessageContent" to son, "lastMessageAt" to once(dakika), "lastMessageFromMe" to benden,
        "unreadCount" to okunmamis, "pomodoro" to pomodoro,
    )

    private fun ayrinti(id: String, tur: String, ad: String?, pomodoro: Boolean, vararg uyeler: Pair<String, String>) = json(
        "id" to id, "type" to tur, "name" to ad, "createdById" to BEN, "createdAt" to once(50_000), "pomodoro" to pomodoro,
        "members" to JSONArray(
            uyeler.mapIndexed { i, (kisi, kisiAdi) ->
                json(
                    "userId" to kisi, "username" to kisiAdi, "joinedAt" to once(50_000),
                    "role" to when (i) { 0 -> "Owner"; 1 -> "Admin"; else -> "Member" },
                )
            },
        ),
    )

    private fun davet(no: Int, not: String?, durum: String, kullanan: String?) = json(
        "id" to kimlik(no), "note" to not, "createdAt" to once(3_000), "expiresAt" to once(-7_000), "status" to durum,
        "redeemedAt" to kullanan?.let { once(500) }, "redeemedByUsername" to kullanan,
    )

    companion object {
        const val UZUN_AD = "gokyuzunde_dolasan_uzun_adli_bir_arkadasim_var"

        val BEN = kimlik(1)
        val BERK = kimlik(2)
        val UZUN = kimlik(3)
        val ELIF = kimlik(4)
        val CAN = kimlik(5)
        val DENIZ = kimlik(6)
        val DM_BERK = kimlik(20)
        val DM_UZUN = kimlik(21)
        val ODA = kimlik(22)
        val GRUP = kimlik(23)

        fun kimlik(no: Int) = "00000000-0000-4000-8000-%012d".format(java.util.Locale.ROOT, no)

        fun once(dakika: Long): String =
            Instant.now().minus(dakika, ChronoUnit.MINUTES).truncatedTo(ChronoUnit.SECONDS).toString()

        private fun json(vararg alanlar: Pair<String, Any?>) = JSONObject().apply {
            alanlar.forEach { (ad, deger) -> put(ad, deger ?: JSONObject.NULL) }
        }
    }
}
