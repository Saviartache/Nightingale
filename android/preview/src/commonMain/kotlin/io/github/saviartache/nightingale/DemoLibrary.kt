package io.github.saviartache.nightingale

internal class DemoLibrary(empty: Boolean) {
    private var songs = linkedMapOf<String, Track>()
    private val playlists = linkedMapOf<Playlist, MutableSet<String>>()
    private val history = mutableListOf<String>()
    private val artistPlays = mutableMapOf<String, Int>()
    private var nextId = 1L
    private var page = "home"
    private var playlist = 0L
    private var query = ""
    private var provider: String? = null
    private var transfers = emptyList<Transfer>()
    private var providers = DemoMusic.providers
    val downloading get() = transfers.any { it.state == "running" }

    init {
        if (!empty) {
            DemoMusic.tracks.associateByTo(songs) { it.id }
            fun ids(vararg indices: Int) = indices.map { DemoMusic.tracks[it].id }.toMutableSet()
            playlists[Playlist(nextId++, "Вечерний город")] = ids(0, 5, 2, 1)
            playlists[Playlist(nextId++, "Для работы")] = ids(3, 4)
            playlists[Playlist(nextId++, "В дороге")] = ids(6, 9, 8, 4)
            ids(12, 4, 5, 7, 0).forEach(::remember)
            val saved = DemoMusic.tracks[8]
            transfers = listOf(Transfer(saved.id, saved.title, "paused", 3_203_072, 8_388_608))
        }
    }

    fun snapshot(queue: List<String>) = Catalog(
        tracks = rows(),
        page = page,
        playlist = playlist,
        busy = false,
        playlists = playlists.keys.toList(),
        providers = providers.values.toList(),
        yandex = "yandex" in providers,
        queue = queue.mapNotNull(songs::get),
        presets = DemoMusic.presets,
        transfers = transfers,
        downloadable = DemoMusic.downloadable,
    )

    fun get(id: String) = songs[id]

    fun remember(id: String) {
        val artist = songs[id]?.artist ?: return
        artistPlays[artist] = artistPlays.getOrElse(artist) { 0 } + 1
        history.remove(id)
        history.add(0, id)
    }

    private fun members(id: Long) = playlists.entries.find { it.key.id == id }?.value

    private fun home(): List<Track> {
        val saved = playlists.values.flatten().toMutableSet()
        for (song in songs.values) {
            if (song.favorite || song.local && song.provider != "local") saved.add(song.id)
        }
        val artists = saved.mapNotNullTo(mutableSetOf()) { songs[it]?.artist }
        return songs.values.filter {
            it.provider in providers && it.id !in saved && it.id !in history &&
                (it.artist in artists || artistPlays.getOrElse(it.artist) { 0 } >= 10)
        }.sortedByDescending { it.artist in artists }
    }

    private fun rows(): List<Track> = when (page) {
        "home" -> home()
        "playlist" -> members(playlist).orEmpty().mapNotNull(songs::get)
        "history" -> history.mapNotNull(songs::get)
        "favorites" -> songs.values.filter { it.favorite }
        "downloads" -> songs.values.filter { it.local && it.provider != "local" }
        "search" -> songs.values.filter { track ->
            (provider == null || provider == track.provider) &&
                listOf(track.title, track.artist, track.album).any { it.contains(query, ignoreCase = true) }
        }
        else -> songs.values.toList()
    }

    private fun browse(target: String, id: Long = 0) {
        page = target
        playlist = if (target == "playlist") id else 0
    }

    fun importTrack(): LocalizedMessage {
        val track = DemoMusic.imports.firstOrNull { it.id !in songs }
            ?: return LocalizedMessage("Все демонстрационные файлы уже в медиатеке", "All demo files are in your library")
        songs = linkedMapOf(track.id to track).also { it.putAll(songs) }
        browse("all")
        return LocalizedMessage("Добавлено · ${track.title}", "Added · ${track.title}")
    }

    fun command(action: String, value: String, number: Long): LocalizedMessage? {
        when (action) {
            "browse" -> browse(value, number)
            "search" -> {
                provider = if (number == 0L) null else {
                    providers.keys.elementAtOrNull(number.toInt() - 1)
                        ?: return LocalizedMessage("Сервис недоступен", "Service unavailable")
                }
                query = value.trim()
                browse("search")
            }
            "link" -> return LocalizedMessage(
                "В предпросмотре доступны только демонстрационные треки", "Only demo tracks are available in the preview",
            )
            "favorite" -> songs[value]?.let { songs[value] = it.copy(favorite = !it.favorite) }
            "login" -> {
                providers = DemoMusic.providers + ("yandex" to "Яндекс Музыка")
                songs[DemoMusic.yandex.id] = DemoMusic.yandex
            }
            "logout" -> {
                providers = DemoMusic.providers
                songs.remove(DemoMusic.yandex.id)
                browse("home")
            }
            "create", "delete", "add", "remove" -> return editPlaylist(action, value, number)
            "download", "pauseDownload", "resumeDownload", "cancelDownload" -> transfer(action, value)
        }
        return null
    }

    private fun editPlaylist(action: String, value: String, id: Long): LocalizedMessage? {
        if (action == "create") {
            val name = value.trim()
            if (name.isBlank()) return LocalizedMessage("Введите название плейлиста", "Enter a playlist name")
            if (playlists.keys.any { it.name == name }) {
                return LocalizedMessage("Плейлист с таким названием уже есть", "A playlist with this name already exists")
            }
            playlists[Playlist(nextId++, name)] = linkedSetOf()
            return null
        }
        val item = playlists.keys.find { it.id == id }
            ?: return LocalizedMessage("Плейлист не найден", "Playlist not found")
        when (action) {
            "delete" -> {
                playlists.remove(item)
                if (playlist == id) browse("home")
            }
            "add" -> {
                if (value !in songs) return LocalizedMessage("Трек не найден", "Track not found")
                if (!playlists.getValue(item).add(value)) {
                    return LocalizedMessage("Трек уже есть в плейлисте", "This track is already in the playlist")
                }
                return LocalizedMessage("Трек добавлен в плейлист", "Track added to playlist")
            }
            "remove" -> playlists.getValue(item).remove(value)
        }
        return null
    }

    private fun transfer(action: String, id: String) {
        val track = songs[id] ?: return
        if (track.local || track.provider !in DemoMusic.downloadable) return
        val current = transfers.find { it.id == id }
        when (action) {
            "download" -> if (current == null) {
                transfers = transfers + Transfer(id, track.title, "running", 0, track.duration * 40)
            }
            "cancelDownload" -> transfers = transfers.filterNot { it.id == id }
            else -> {
                val state = if (action == "pauseDownload") "paused" else "running"
                transfers = transfers.map { if (it.id == id) it.copy(state = state) else it }
            }
        }
    }

    fun advanceTransfers() {
        transfers = transfers.mapNotNull { item ->
            if (item.state != "running") return@mapNotNull item
            val size = item.bytes + 256 * 1024
            if (size < item.total) return@mapNotNull item.copy(bytes = size)
            songs[item.id]?.let { songs[item.id] = it.copy(local = true) }
            null
        }
    }
}
