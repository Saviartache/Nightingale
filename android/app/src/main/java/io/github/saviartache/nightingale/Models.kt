package io.github.saviartache.nightingale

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
    val service: TrackService? = null,
)

internal data class TrackService(
    val name: String,
    val icon: Int,
    val rgb: Int,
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
