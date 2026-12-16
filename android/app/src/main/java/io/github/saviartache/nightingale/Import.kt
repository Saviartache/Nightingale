package io.github.saviartache.nightingale

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Log
import java.io.File
import java.io.IOException
import java.util.UUID

private const val MaxBytes = 8L * 1024 * 1024 * 1024
private val invalidName = Regex("""[\\/:\p{Cc}]""")

internal fun importName(value: String): String? {
    val name = value.replace(invalidName, "_").trim().trimEnd('.', ' ')
    return name.takeIf { it.isNotBlank() && it.toByteArray().size <= 255 }
}

internal fun importAudio(context: Context, uri: Uri, submit: (String) -> Boolean): Boolean {
    if (uri.scheme != ContentResolver.SCHEME_CONTENT) return false
    val folder = File(context.filesDir, "temp/${UUID.randomUUID()}")
    val resolver = context.contentResolver
    var file: File? = null
    var accepted = false
    try {
        val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { cursor -> if (cursor.moveToFirst()) cursor.getString(0) else null }
            ?.let(::importName) ?: return false
        if (!folder.mkdirs()) return false
        file = File(folder, name)
        val buffer = ByteArray(128 * 1024)
        var total = 0L
        resolver.openInputStream(uri)?.use { source ->
            file.outputStream().use { out ->
                while (true) {
                    val count = source.read(buffer)
                    if (count < 0) break
                    total += count
                    if (total > MaxBytes || count == 0) return false
                    out.write(buffer, 0, count)
                }
            }
        } ?: return false
        accepted = total > 0 && submit("${folder.name}/$name")
        return accepted
    } catch (_: IOException) {
        return false
    } catch (_: RuntimeException) {
        // A document provider can revoke access or disappear during a copy.
        return false
    } finally {
        if (!accepted && file != null) {
            if (file.exists() && !file.delete() || !folder.delete()) {
                Log.w("Nightingale", "Не удалось удалить временный аудиофайл")
            }
        }
    }
}
