package com.aykutcincik.mimir.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

@Composable
private fun Line(width: Dp, height: Dp) {
    Box(
        Modifier
            .size(width = width, height = height)
            .clip(CircleShape)
            .background(MaterialTheme.colorScheme.secondaryContainer),
    )
}

// Sohbette kendiliğinden oynayan bir şey yok; yüklenirken satırın duran izi görünür.
@Composable
fun ShimmerConversationCard() {
    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surface,
    ) {
        Row(
            modifier = Modifier.padding(12.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                Modifier
                    .size(40.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.secondaryContainer),
            )
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Line(width = 120.dp, height = 12.dp)
                Line(width = 200.dp, height = 10.dp)
            }
        }
    }
}
