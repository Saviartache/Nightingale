package io.github.saviartache.nightingale.playback

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Log
import io.github.saviartache.nightingale.Bridge
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException

internal fun decodeArtwork(root: File, path: String, side: Int): Bitmap? {
    val size = side.coerceIn(1, 1024)
    try {
        val remote = if ('\n' in path) Bridge.cover(path) ?: return null else null
        if (remote == null) {
            val image = File(path).canonicalFile
            if (image.parentFile != root.canonicalFile.resolve("artwork") ||
                image.length() !in 1..8L * 1024 * 1024
            ) return null
        }
        val options = BitmapFactory.Options().apply {
            inJustDecodeBounds = true
            inSampleSize = 1
        }
        fun decode() = if (remote != null) {
            BitmapFactory.decodeByteArray(remote, 0, remote.size, options)
        } else {
            BitmapFactory.decodeFile(path, options)
        }
        decode()
        if (options.outWidth !in 1..4096 || options.outHeight !in 1..4096) return null
        val dimension = maxOf(options.outWidth, options.outHeight)
        while (dimension > options.inSampleSize * size) options.inSampleSize *= 2
        options.inJustDecodeBounds = false
        return decode()
    } catch (_: IOException) {
        Log.w("Nightingale", "Не удалось прочитать обложку")
        return null
    }
}

// Use a small, metadata-free copy in the system session. Never export private file URIs.
internal fun notificationArtwork(root: File, path: String): ByteArray? {
    val bitmap = decodeArtwork(root, path, 320) ?: return null
    return try {
        val bytes = ByteArrayOutputStream()
        if (bitmap.compress(Bitmap.CompressFormat.JPEG, 85, bytes) && bytes.size() <= 96 * 1024) {
            bytes.toByteArray()
        } else null
    } finally {
        bitmap.recycle()
    }
}
