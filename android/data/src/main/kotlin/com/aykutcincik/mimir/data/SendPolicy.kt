package com.aykutcincik.mimir.data

/** Bir mesajın şifrelenmeden gönderilip gönderilemeyeceğinin tek karar yeri. */
object SendPolicy {
    /**
     * Sohbet türünü sunucu bildirir; bu cihazın birebir bildiği sohbet sonradan grup
     * gösterilse de düz gönderilmez.
     */
    fun allowsPlaintext(isGroup: Boolean, knownDirect: Boolean): Boolean = isGroup && !knownDirect
}
