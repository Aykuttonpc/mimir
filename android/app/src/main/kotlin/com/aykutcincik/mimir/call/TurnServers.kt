package com.aykutcincik.mimir.call

import com.aykutcincik.mimir.Apis
import com.aykutcincik.mimir.data.ApiResult
import org.webrtc.PeerConnection

/**
 * Mimir'in kendi aktarma sunucuları. Alınamazsa boş döner: dış bir STUN sunucusuna düşülmez,
 * kimin aradığını IP adresiyle öğrenirdi.
 */
suspend fun turnServers(accessToken: String): List<PeerConnection.IceServer> {
    val api = Apis.call(accessToken)
    val answer = try {
        api.getTurnCredentials()
    } finally {
        api.close()
    }
    val given = (answer as? ApiResult.Success)?.value ?: return emptyList()
    return given.urls.map {
        PeerConnection.IceServer.builder(it).setUsername(given.username).setPassword(given.credential).createIceServer()
    }
}
