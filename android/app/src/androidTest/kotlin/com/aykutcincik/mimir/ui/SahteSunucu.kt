package com.aykutcincik.mimir.ui

import java.io.BufferedInputStream
import java.io.InputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketException
import kotlin.concurrent.thread

/** Yalnızca bu cihazdan erişilen küçük HTTP sunucusu. Bilinmeyen adres 404 alır; hiçbir istek dışarı çıkmaz. */
internal class SahteSunucu(private val yanitla: (Istek) -> String?) : AutoCloseable {
    class Istek(val yontem: String, val yol: String, val govde: String)

    private val soket = ServerSocket(0, 50, InetAddress.getByName("127.0.0.1"))
    val adres = "http://127.0.0.1:${soket.localPort}"

    init {
        thread(isDaemon = true, name = "sahte-sunucu") {
            while (true) {
                val istemci = try {
                    soket.accept()
                } catch (_: SocketException) {
                    break
                }
                // İstemci yarıda bırakabilir; sınamayı düşürecek olan ekranın kendisidir.
                thread(isDaemon = true) { runCatching { istemci.use(::konus) } }
            }
        }
    }

    private fun konus(istemci: Socket) {
        val giris = BufferedInputStream(istemci.getInputStream())
        val ilk = giris.satir().split(' ')
        var uzunluk = 0
        while (true) {
            val baslik = giris.satir()
            if (baslik.isEmpty()) break
            if (baslik.startsWith("content-length:", ignoreCase = true)) uzunluk = baslik.substringAfter(':').trim().toInt()
        }
        val govde = ByteArray(uzunluk)
        var okunan = 0
        while (okunan < uzunluk) {
            val n = giris.read(govde, okunan, uzunluk - okunan)
            if (n < 0) return
            okunan += n
        }
        val yanit = yanitla(Istek(ilk[0], ilk[1].substringBefore('?').trim('/'), String(govde, Charsets.UTF_8)))
        val veri = (yanit ?: """{"error":"yok"}""").toByteArray(Charsets.UTF_8)
        val durum = if (yanit == null) "404 Not Found" else "200 OK"
        istemci.getOutputStream().apply {
            write(
                "HTTP/1.1 $durum\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: ${veri.size}\r\nConnection: close\r\n\r\n"
                    .toByteArray(Charsets.US_ASCII),
            )
            write(veri)
            flush()
        }
    }

    private fun InputStream.satir(): String {
        val satir = StringBuilder()
        while (true) {
            val c = read()
            if (c < 0 || c == '\n'.code) break
            if (c != '\r'.code) satir.append(c.toChar())
        }
        return satir.toString()
    }

    override fun close() = soket.close()
}
