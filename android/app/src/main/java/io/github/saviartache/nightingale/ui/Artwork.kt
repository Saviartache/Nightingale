package io.github.saviartache.nightingale.ui

import android.graphics.Bitmap
import android.util.LruCache
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.runtime.produceState
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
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
internal fun coverBitmap(path: String, large: Boolean): ImageBitmap? {
    val context = LocalContext.current
    return key(path, large) {
        produceState<ImageBitmap?>(initialValue = null) {
            value = withContext(Artwork.decoder) {
                Artwork.load(context.filesDir, path, if (large) 1024 else 160)?.asImageBitmap()
            }
        }.value
    }
}
