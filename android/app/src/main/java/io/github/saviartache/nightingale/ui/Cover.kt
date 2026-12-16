package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp

@Composable
internal fun Cover(path: String?, modifier: Modifier, large: Boolean = false) {
    val image = if (path == null) null else coverBitmap(path, large)
    when {
        image != null -> Image(
            image, null, modifier.clip(if (large) Surface else Control),
            contentScale = ContentScale.Crop,
        )
        large -> Vinyl(modifier)
        else -> Box(
            modifier.background(colors.surface, Control).border(1.dp, colors.outline, Control),
            contentAlignment = Alignment.Center,
        ) { Mark(Glyph.NOTE) }
    }
}

@Composable
private fun Vinyl(modifier: Modifier) {
    val sleeve = remember {
        Brush.linearGradient(
            0f to Color(0xFF7678BB), .54f to Color(0xFF3C4774), 1f to Color(0xFF181935),
        )
    }
    val disc = remember {
        Brush.linearGradient(
            0f to Night, .32f to Color(0xFF35384D), .52f to Night,
            .85f to Color(0xFF242639), 1f to Night,
        )
    }
    BoxWithConstraints(modifier.background(sleeve, Surface), contentAlignment = Alignment.Center) {
        Spacer(
            Modifier.fillMaxSize(.78f).background(disc, CircleShape)
                .border(2.dp, Color.White.copy(alpha = .15f), CircleShape),
        )
        Spacer(Modifier.fillMaxSize(.32f).background(colors.primary, CircleShape))
        Mark(Glyph.NOTE, (maxWidth.value * .18f).toInt().coerceAtLeast(1), Night)
    }
}
