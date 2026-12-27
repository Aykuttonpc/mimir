package com.aykutcincik.mimir.data

/** Bir mesajın şifrelenmeden gönderilip gönderilemeyeceğinin tek karar yeri. */
object SendPolicy {
    /**
     * Sohbet türünü sunucu bildirir; bu cihazın birebir ya da şifreli bildiği sohbet
     * sonradan başka türlü gösterilse de düz gönderilmez.
     */
    fun allowsPlaintext(isGroup: Boolean, knownDirect: Boolean, encrypted: Boolean): Boolean =
        isGroup && !knownDirect && !encrypted
}
