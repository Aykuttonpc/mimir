package com.aykutcincik.mimir.ui.call

import android.Manifest
import android.util.Rational
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.ScreenShare
import androidx.compose.material.icons.filled.MicOff
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import com.aykutcincik.mimir.call.CallDevices
import com.aykutcincik.mimir.call.group.GroupCallEngine
import com.aykutcincik.mimir.call.group.GroupCalls
import com.aykutcincik.mimir.crypto.ffi.PeerStatus
import com.aykutcincik.mimir.crypto.ffi.Showing
import com.aykutcincik.mimir.crypto.ffi.Source
import com.aykutcincik.mimir.ui.components.MimirAvatar
import org.webrtc.VideoTrack

/**
 * Grup araması: önce kimlerin aramada olduğu, katılınca karolar ya da büyük görüntü. [direct] iki kişilik
 * aramadır; bitince ekran kendiliğinden kapanır. [onLeft] arama bitince, [onBack] sürerken çıkmak içindir.
 */
@Composable
fun GroupCallScreen(
    conversationId: String,
    title: String,
    myName: String,
    autoJoin: Boolean,
    onBack: () -> Unit,
    direct: Boolean = false,
    onLeft: () -> Unit = onBack,
) {
    val active by GroupCalls.state.collectAsState()
    val mine = active?.takeIf { it.conversationId.equals(conversationId, ignoreCase = true) }
    val withMicrophone = rememberPermitted(Manifest.permission.RECORD_AUDIO, NO_MICROPHONE)
    val join = { withMicrophone { GroupCalls.join(conversationId, title, direct) } }
    var asked by remember { mutableStateOf(false) }

    LaunchedEffect(conversationId) {
        GroupCalls.refresh(conversationId)
        if (autoJoin && !asked && active == null) {
            asked = true
            join()
        }
    }
    var was by remember { mutableStateOf(false) }
    LaunchedEffect(mine == null) {
        if (mine != null) was = true else if (was && direct) onLeft()
    }
    BackHandler(onBack = onBack)

    if (mine == null) {
        Lobby(conversationId, title, direct, elsewhere = active?.title, onJoin = join, onBack = onBack)
    } else {
        InCall(mine, myName, onBack, onLeft)
    }
}

@Composable
private fun Lobby(conversationId: String, title: String, direct: Boolean, elsewhere: String?, onJoin: () -> Unit, onBack: () -> Unit) {
    val rosters by GroupCalls.rosters.collectAsState()
    val people = rosters.entries.firstOrNull { it.key.equals(conversationId, ignoreCase = true) }?.value.orEmpty()
    Column(Modifier.fillMaxSize().safeDrawingPadding()) {
        CallTopBar(title, null, onBack)
        Column(
            modifier = Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
        ) {
            Text(
                text = when {
                    direct -> if (people.isEmpty()) "$title ile sesli ya da görüntülü konuş." else "$title aramada."
                    people.isEmpty() -> "Şu anda aramada kimse yok."
                    else -> "Aramada ${people.size} kişi var"
                },
                style = MaterialTheme.typography.titleMedium,
                textAlign = TextAlign.Center,
            )
            for (person in people) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    MimirAvatar(username = nameOf(person.username), size = 36.dp)
                    Text(nameOf(person.username), style = MaterialTheme.typography.bodyLarge)
                }
            }
            if (elsewhere != null) {
                Text(
                    text = "Katılırsan \"$elsewhere\" aramasından ayrılırsın.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.error,
                    textAlign = TextAlign.Center,
                )
            }
            Text(
                text = "Katılınca mikrofonun açılır, kameran kapalı başlar.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
            Button(onClick = onJoin) { Text(if (people.isNotEmpty()) "Aramaya katıl" else if (direct) "Ara" else "Arama başlat") }
        }
    }
}

private fun nameOf(username: String) = username.ifBlank { "Katılımcı" }

private class Tile(
    val session: String,
    val name: String,
    val own: Boolean,
    val muted: Boolean,
    val speaking: Boolean,
    val sharing: Boolean,
    /** Bağlantı kurulmadıysa nedeni. */
    val status: String?,
    val camera: VideoTrack?,
    val mirror: Boolean,
) {
    val description: String
        get() = listOfNotNull(
            name,
            status,
            if (muted) "mikrofonu kapalı" else "mikrofonu açık",
            if (camera != null) "kamerası açık" else null,
            if (sharing) "ekranını paylaşıyor" else null,
            if (speaking) "konuşuyor" else null,
        ).joinToString(", ")
}

private fun statusText(status: PeerStatus): String? = when (status) {
    PeerStatus.CONNECTED -> null
    PeerStatus.CONNECTING -> "bağlanıyor…"
    PeerStatus.RECONNECTING -> "yeniden bağlanıyor…"
    PeerStatus.NEEDS_APPROVAL -> "Güvenlik kodu değişti, önce sohbetten onayla"
    PeerStatus.OUTDATED -> "Mimir'i güncellemesi gerekiyor"
}

private fun callDetail(joining: Boolean, direct: Boolean, calling: Boolean, count: Int) = when {
    joining -> "bağlanıyor…"
    calling -> "aranıyor…"
    direct -> "aramadasın"
    else -> "$count kişi"
}

@Composable
private fun InCall(active: GroupCalls.Active, myName: String, onBack: () -> Unit, onLeft: () -> Unit) {
    val ctx = LocalContext.current
    val audio = CallDevices.audio(ctx)
    val call = active.call
    val view = call.view
    val small by Pip.small.collectAsState()
    val ownCamera by active.camera.track.collectAsState()
    val front by active.camera.front.collectAsState()
    var pinned by remember { mutableStateOf<String?>(null) }
    var bare by remember { mutableStateOf(false) }

    val peers = view?.peers.orEmpty()
    val calling = active.direct && peers.isEmpty()
    val tiles = buildList {
        if (calling) {
            add(
                Tile(
                    session = "", name = active.title, own = false, muted = false, speaking = false, sharing = false,
                    status = "aranıyor…", camera = null, mirror = false,
                ),
            )
        }
        add(
            Tile(
                session = GroupCallEngine.ME, name = "$myName (sen)", own = true, muted = call.muted,
                speaking = GroupCallEngine.ME in call.speaking, sharing = view?.screen == true, status = null,
                camera = ownCamera, mirror = front,
            ),
        )
        for (peer in peers) {
            add(
                Tile(
                    session = peer.session, name = nameOf(peer.username), own = false, muted = peer.muted,
                    speaking = peer.session in call.speaking, sharing = peer.screen, status = statusText(peer.status),
                    camera = if (peer.camera) call.videos[peer.session]?.camera else null, mirror = false,
                ),
            )
        }
    }
    val stage = view?.stage
    val stageTile = stage?.let { at -> tiles.firstOrNull { it.session == at.session } }
    val stageTrack = stage?.let { at ->
        call.videos[at.session]?.let { if (at.source == Source.SCREEN) it.screen else it.camera }
    }
    val watching = stage != null || tiles.any { it.camera != null }

    LaunchedEffect(pinned, tiles.none { it.session == pinned }) {
        if (tiles.none { it.session == pinned }) pinned = null
    }
    LaunchedEffect(stage == null) { if (stage == null) bare = false }
    ReportShowing(small, pinned)
    LaunchedEffect(watching) { audio.setWatching(watching) }
    KeepScreenOn(watching)
    SideEffect {
        Pip.shape = when {
            view?.screen == true -> null
            stage?.source == Source.SCREEN -> Rational(16, 9)
            peers.any { it.camera } -> Rational(3, 4)
            else -> null
        }
    }
    DisposableEffect(Unit) {
        onDispose {
            Pip.shape = null
            audio.setWatching(false)
        }
    }

    if (small) {
        Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surfaceVariant), contentAlignment = Alignment.Center) {
            if (stageTrack != null) VideoPane(stageTrack, Modifier.fillMaxSize(), whole = stage?.source == Source.SCREEN)
            else MimirAvatar(username = stageTile?.name ?: active.title, size = 64.dp, group = stageTile == null)
        }
        return
    }

    val header = @Composable {
        CallTopBar(active.title, callDetail(call.joining, active.direct, calling, tiles.size), onBack)
        CallNotices(call.held, view?.screen == true, audio::resume)
    }
    val people = @Composable { modifier: Modifier ->
        if (stage != null && stageTile != null) {
            Stage(stageTile, stageTrack, stage.source, modifier, onTap = { bare = !bare })
        } else {
            Grid(tiles, modifier) { pinned = it.session }
        }
    }
    val rest = if (stage?.source == Source.CAMERA) tiles.filter { it !== stageTile } else tiles

    BoxWithConstraints(Modifier.fillMaxSize().safeDrawingPadding()) {
        val wide = maxWidth > maxHeight
        if (wide) {
            Row(Modifier.fillMaxSize()) {
                Column(Modifier.weight(1f).fillMaxHeight()) {
                    if (!bare) header()
                    people(Modifier.weight(1f).fillMaxWidth())
                }
                if (stage != null && !bare) {
                    LazyColumn(Modifier.fillMaxHeight().padding(horizontal = 6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        items(rest, key = { it.session }) { tile -> TileBox(tile, Modifier.size(120.dp, 90.dp), compact = true) { pinned = tile.session } }
                    }
                }
                if (!bare) {
                    Column(Modifier.fillMaxHeight().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.Center) {
                        Controls(active, stage != null && pinned != null, onUnpin = { pinned = null }, onLeft = onLeft)
                    }
                }
            }
        } else {
            Column(Modifier.fillMaxSize()) {
                if (!bare) header()
                people(Modifier.weight(1f).fillMaxWidth())
                if (stage != null && !bare) {
                    LazyRow(Modifier.fillMaxWidth().padding(6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        items(rest, key = { it.session }) { tile -> TileBox(tile, Modifier.size(120.dp, 90.dp), compact = true) { pinned = tile.session } }
                    }
                }
                if (!bare) ControlRow { Controls(active, stage != null && pinned != null, onUnpin = { pinned = null }, onLeft = onLeft) }
            }
        }
    }
}

/**
 * Çekirdeğe neyin görüldüğünü bildirir; görünmeyen görüntü istenmez. Ekran kapalıyken Compose yeniden
 * çizmediği için yaşam döngüsü doğrudan dinlenir.
 */
@Composable
private fun ReportShowing(small: Boolean, pinned: String?) {
    val owner = LocalLifecycleOwner.current
    val wanted by rememberUpdatedState(pinned)
    fun now() = if (Pip.small.value) Showing.STAGE_ONLY else Showing.FULL
    DisposableEffect(owner) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_START -> GroupCalls.show(now(), wanted)
                Lifecycle.Event.ON_STOP -> GroupCalls.show(Showing.HIDDEN, wanted)
                else -> Unit
            }
        }
        owner.lifecycle.addObserver(observer)
        onDispose {
            owner.lifecycle.removeObserver(observer)
            GroupCalls.show(Showing.HIDDEN, null)
        }
    }
    LaunchedEffect(small, pinned) {
        if (owner.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) GroupCalls.show(now(), pinned)
    }
}

@Composable
fun KeepScreenOn(on: Boolean) {
    val view = LocalView.current
    DisposableEffect(on) {
        view.keepScreenOn = on
        onDispose { view.keepScreenOn = false }
    }
}

@Composable
private fun CallTopBar(title: String, detail: String?, onBack: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onBack) {
            Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Geri")
        }
        Column(Modifier.weight(1f)) {
            Text(
                text = title,
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.semantics { heading() },
            )
            if (detail != null) {
                Text(detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

@Composable
private fun CallNotices(held: Boolean, sharing: Boolean, onResume: () -> Unit) {
    if (sharing) CallNotice("Ekranın paylaşılıyor", "Durdur") { GroupCalls.setScreen(false) }
    if (held) CallNotice("Telefon görüşmesi sürüyor; ses durduruldu", "Devam et", onResume)
}

/** Aramanın üstünde duran, tek düğmeli uyarı. */
@Composable
fun CallNotice(text: String, action: String, onClick: () -> Unit) {
    Surface(color = MaterialTheme.colorScheme.errorContainer, contentColor = MaterialTheme.colorScheme.onErrorContainer, modifier = Modifier.fillMaxWidth()) {
        Row(Modifier.padding(start = 16.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(text, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f).padding(vertical = 8.dp))
            TextButton(onClick = onClick) { Text(action, color = MaterialTheme.colorScheme.onErrorContainer) }
        }
    }
}

@Composable
private fun Stage(tile: Tile, track: VideoTrack?, source: Source, modifier: Modifier, onTap: () -> Unit) {
    val label = if (source == Source.SCREEN) "${tile.name} ekranını paylaşıyor" else "${tile.name}, büyük görüntü"
    Box(modifier.background(MaterialTheme.colorScheme.surfaceVariant), contentAlignment = Alignment.Center) {
        if (track == null) {
            CircularProgressIndicator()
        } else {
            ZoomPane(track, "$label. İki parmakla büyütebilirsin.", Modifier.fillMaxSize(), mirror = tile.mirror, onTap = onTap)
        }
        NameTag(tile, if (source == Source.SCREEN) "${tile.name} · ekran" else tile.name, Modifier.align(Alignment.BottomStart))
    }
}

@Composable
private fun Grid(tiles: List<Tile>, modifier: Modifier, onPin: (Tile) -> Unit) {
    BoxWithConstraints(modifier.padding(6.dp)) {
        val columns = columnsFor(tiles.size, maxWidth.value, maxHeight.value)
        Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for (row in tiles.chunked(columns)) {
                Row(Modifier.weight(1f).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    for (tile in row) TileBox(tile, Modifier.weight(1f).fillMaxHeight(), compact = false) { onPin(tile) }
                    repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

@Composable
private fun TileBox(tile: Tile, modifier: Modifier, compact: Boolean, onPin: () -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    val colors = MaterialTheme.colorScheme
    Box(
        modifier = modifier
            .clip(shape)
            .background(colors.surfaceVariant)
            .border(3.dp, if (tile.speaking) colors.primary else colors.surfaceVariant, shape)
            .then(
                // Kendi görüntün büyütülmez; görüntüsü olmayan da.
                if (tile.own || tile.camera == null) Modifier
                else Modifier.clickable(onClickLabel = "Büyüt", onClick = onPin),
            ),
    ) {
        Box(Modifier.fillMaxSize().clearAndSetSemantics { contentDescription = tile.description }) {
            if (tile.camera != null) {
                VideoPane(tile.camera, Modifier.fillMaxSize().padding(3.dp), mirror = tile.mirror)
            } else {
                Column(
                    modifier = Modifier.align(Alignment.Center).padding(8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    MimirAvatar(username = tile.name, size = if (compact) 36.dp else 72.dp)
                    if (tile.status != null && !compact) {
                        Text(tile.status, style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant, textAlign = TextAlign.Center)
                    }
                }
            }
            NameTag(tile, tile.name, Modifier.align(Alignment.BottomStart))
        }
    }
}

@Composable
private fun NameTag(tile: Tile, text: String, modifier: Modifier) {
    val colors = MaterialTheme.colorScheme
    Row(
        modifier = modifier
            .padding(8.dp)
            .clip(RoundedCornerShape(8.dp))
            .background(colors.surface.copy(alpha = 0.85f))
            .padding(horizontal = 8.dp, vertical = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (tile.muted) Icon(Icons.Filled.MicOff, contentDescription = "Mikrofonu kapalı", tint = colors.error, modifier = Modifier.size(14.dp))
        if (tile.sharing) Icon(Icons.AutoMirrored.Filled.ScreenShare, contentDescription = "Ekranını paylaşıyor", tint = colors.primary, modifier = Modifier.size(14.dp))
        Text(text, style = MaterialTheme.typography.labelMedium, color = colors.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ControlRow(content: @Composable () -> Unit) {
    FlowRow(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
    ) { content() }
}

@Composable
private fun Controls(active: GroupCalls.Active, pinned: Boolean, onUnpin: () -> Unit, onLeft: () -> Unit) {
    val colors = themedCallColors()
    val view = active.call.view
    val ready = view != null
    val withCamera = rememberPermitted(Manifest.permission.CAMERA, NO_CAMERA)
    val askScreen = rememberScreenAsk { GroupCalls.shareScreen(it) }
    val camera = view?.camera == true
    val screen = view?.screen == true

    if (pinned) UnpinButton(colors, onUnpin)
    MicButton(active.call.muted, colors) { GroupCalls.setMuted(!active.call.muted) }
    if (ready) {
        CameraButton(camera, view?.cameraPending == true, colors) {
            if (camera) GroupCalls.setCamera(false) else withCamera { GroupCalls.setCamera(true) }
        }
        if (camera) SwitchCameraButton(colors) { GroupCalls.switchCamera() }
        ScreenButton(screen, view?.screenPending == true, colors) {
            if (screen) GroupCalls.setScreen(false) else askScreen()
        }
    }
    AudioRouteButton(colors)
    LeaveButton(if (active.direct) "Aramayı bitir" else "Aramadan ayrıl", colors) {
        GroupCalls.leave()
        onLeft()
    }
}
