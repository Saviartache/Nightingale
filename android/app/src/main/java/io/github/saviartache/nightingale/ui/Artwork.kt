package io.github.saviartache.nightingale.ui

import android.graphics.Bitmap
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import io.github.saviartache.nightingale.playback.decodeArtwork
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

private object Artwork {
    val decoder = Dispatchers.IO.limitedParallelism(2)
    private val cache = object : LruCache<String, Bitmap>(6 * 1024 * 1024) {
        override fun sizeOf(key: String, value: Bitmap) = value.allocationByteCount
    }

    fun load(root: File, path: String, side: Int): Bitmap? {
        val key = "$side/$path"
        cache.get(key)?.let { return it }
        return decodeArtwork(root, path, side)?.also { cache.put(key, it) }
    }
}

@Composable
internal fun Cover(path: String?, modifier: Modifier, large: Boolean = false) {
    val context = LocalContext.current
    val image = if (path == null) null else key(path, large) {
        produceState<Bitmap?>(initialValue = null) {
            value = withContext(Artwork.decoder) {
                Artwork.load(context.filesDir, path, if (large) 1024 else 160)
            }
        }.value
    }
    when {
        image != null -> Image(
            image.asImageBitmap(), null, modifier.clip(if (large) Surface else Control),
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
