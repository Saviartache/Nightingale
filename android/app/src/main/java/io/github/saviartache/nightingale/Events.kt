package io.github.saviartache.nightingale

import org.json.JSONObject

private fun JSONObject.track() = Track(
    getString("id"), getString("title"), getString("artist"), getString("album"),
    getLong("duration"), if (isNull("artwork")) null else getString("artwork"),
    getBoolean("favorite"), getString("provider"), getBoolean("local"), getString("quality"),
    optJSONObject("service")?.let {
        TrackService(
            it.getString("name"), it.getInt("icon"), it.getInt("rgb"),
        )
    },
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
