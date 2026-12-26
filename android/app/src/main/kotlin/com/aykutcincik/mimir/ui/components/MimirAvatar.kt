package com.aykutcincik.mimir.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.aykutcincik.mimir.Avatars

// PC ile aynı hesap: bir kişi her cihazda aynı renkte görünür.
private fun avatarColor(name: String): Color {
    var hue = 0
    var i = 0
    while (i < name.length) {
        val point = name.codePointAt(i)
        hue = (hue * 31 + point) % 360
        i += Character.charCount(point)
    }
    return Color.hsl(hue.toFloat(), 0.45f, 0.32f)
}

/**
 * Kişinin fotoğrafı; yoksa adın baş harfi, kişiye sabit renk üstünde.
 * @param ring kendi resminde altın halka
 * @param online sağ altta duran yeşil nokta
 * @param group ad bir gruba ait; aynı adlı kişinin fotoğrafı gösterilmez
 */
@Composable
fun MimirAvatar(
    username: String,
    modifier: Modifier = Modifier,
    size: Dp = 40.dp,
    ring: Boolean = false,
    online: Boolean = false,
    group: Boolean = false,
) {
    val photo = if (group) null else Avatars.photos[username]
    val initial = username.firstOrNull()?.uppercaseChar()?.toString() ?: "?"
    val cs = MaterialTheme.colorScheme
    // Harf daireyle büyür; sistem yazı boyutu büyütülünce taşmaz.
    val letter = with(LocalDensity.current) { (size * 0.44f).toSp() }

    Box(modifier = modifier.size(size)) {
        Box(
            modifier = Modifier
                .size(size)
                .let { if (ring) it.border(2.dp, cs.secondary, CircleShape) else it }
                .clip(CircleShape)
                .background(avatarColor(username)),
            contentAlignment = Alignment.Center,
        ) {
            if (photo != null) {
                Image(photo.image, contentDescription = null, modifier = Modifier.size(size), contentScale = ContentScale.Crop)
            } else {
                Text(
                    text = initial,
                    style = MaterialTheme.typography.titleMedium.copy(fontSize = letter, lineHeight = letter),
                    color = Color.White,
                )
            }
        }

        if (online) {
            Box(
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .size((size * 0.3f).coerceAtLeast(12.dp))
                    .clip(CircleShape)
                    .background(cs.surface)
                    .border(2.dp, cs.surface, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    modifier = Modifier
                        .size((size * 0.3f).coerceAtLeast(12.dp) - 4.dp)
                        .clip(CircleShape)
                        .background(cs.tertiary),
                )
            }
        }
    }
}
