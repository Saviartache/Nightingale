package io.github.saviartache.nightingale

import org.json.JSONObject

internal data class Track(
    val id: String,
    val title: String,
    val artist: String,
    val album: String,
    val duration: Long,
    val artwork: String?,
    val favorite: Boolean,
    val provider: String,
    val local: Boolean,
    val quality: String,
)

internal data class Playlist(val id: Long, val name: String)

internal data class Transfer(
    val id: String,
    val title: String,
    val state: String,
    val bytes: Long,
    val total: Long,
)

internal data class Catalog(
    val tracks: List<Track> = emptyList(),
    val page: String = "home",
    val playlist: Long = 0,
    val more: Boolean = false,
    val busy: Boolean = true,
    val playlists: List<Playlist> = emptyList(),
    val providers: List<String> = emptyList(),
    val yandex: Boolean = false,
    val queue: List<Track> = emptyList(),
    val presets: List<String> = emptyList(),
    val transfers: List<Transfer> = emptyList(),
    val downloadable: List<String> = emptyList(),
)

internal data class Playback(
    val track: Track? = null,
    val playing: Boolean = false,
    val loading: Boolean = false,
    val position: Long = 0,
    val duration: Long = 0,
    val next: Boolean = false,
    val speed: Float = 1f,
    val shuffle: Boolean = false,
    val repeat: Int = 0,
    val preset: String = "",
)

private fun JSONObject.track() = Track(
    getString("id"), getString("title"), getString("artist"), getString("album"),
    getLong("duration"), if (isNull("artwork")) null else getString("artwork"),
    getBoolean("favorite"), getString("provider"), getBoolean("local"), getString("quality"),
)

internal fun JSONObject.playback() = Playback(
    optJSONObject("track")?.track(), getBoolean("playing"), getBoolean("loading"),
    getLong("position"), getLong("duration"), getBoolean("next"),
    getDouble("speed").toFloat(), getBoolean("shuffle"), getInt("repeat"), getString("preset"),
)

private fun JSONObject.tracks() = getJSONArray("tracks").let { rows ->
    List(rows.length()) { rows.getJSONObject(it).track() }
}

private fun JSONObject.strings(key: String) = getJSONArray(key).let { values ->
    List(values.length()) { values.getString(it) }
}

internal fun Catalog.applyEvent(type: String, data: JSONObject): Catalog = with(data) {
    when (type) {
        "catalog" -> copy(
            tracks = tracks(), more = getBoolean("more"),
            page = getString("page"), playlist = getLong("playlist"),
        )
        "queue" -> copy(queue = tracks())
        "busy" -> copy(busy = getBoolean("busy"))
        "presets" -> copy(presets = strings("presets"))
        "library" -> copy(
            providers = strings("providers"),
            downloadable = strings("downloadable"),
            yandex = getBoolean("yandex"),
            playlists = getJSONArray("playlists").let { list ->
                List(list.length()) { index ->
                    val item = list.getJSONObject(index)
                    Playlist(item.getLong("id"), item.getString("name"))
                }
            },
        )
        "transfer" -> {
            val id = getString("id")
            val state = getString("state")
            val items = transfers.toMutableList()
            val index = items.indexOfFirst { it.id == id }
            if (state == "removed") {
                if (index >= 0) items.removeAt(index)
            } else {
                val next = Transfer(id, getString("title"), state, getLong("bytes"), getLong("total"))
                if (index < 0) items.add(next) else items[index] = next
            }
            copy(transfers = items)
        }
        else -> throw org.json.JSONException("Неизвестный ответ плеера")
    }
}
