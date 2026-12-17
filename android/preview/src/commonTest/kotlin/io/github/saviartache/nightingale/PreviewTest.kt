package io.github.saviartache.nightingale

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class PreviewTest {
    @Test
    fun occasionalPlayDoesNotQualifyAnUnsavedArtist() {
        val library = DemoLibrary(empty = false)
        val heard = DemoMusic.tracks.first { it.artist == "Theo Vale Trio" }
        fun picks() = library.snapshot(emptyList()).tracks
        repeat(8) { library.remember(heard.id) }
        assertFalse(picks().any { it.artist == heard.artist })
        library.remember(heard.id)
        assertEquals(heard.artist, picks().last().artist)
        assertFalse(heard in picks())
    }

    @Test
    fun homeShowsUnheardSongsBySavedArtists() {
        val library = DemoLibrary(empty = false)
        fun catalog() = library.snapshot(emptyList())
        val home = catalog()
        val saved = home.playlists.flatMap { playlist ->
            library.command("browse", "playlist", playlist.id)
            catalog().tracks
        }
        library.command("browse", "history", 0)
        val history = catalog().tracks
        assertTrue(home.tracks.isNotEmpty())
        for (track in home.tracks) {
            assertFalse(track.local || track.favorite || track in history || track in saved)
            assertTrue(saved.any { it.artist == track.artist })
        }
        library.remember(home.tracks.first().id)
        library.command("browse", "home", 0)
        assertFalse(home.tracks.first() in catalog().tracks)
    }

    @Test
    fun importingIntoAnEmptyLibraryDoesNotStartPlayback() {
        val library = DemoLibrary(empty = true)
        val player = DemoPlayer(library)
        assertTrue(library.snapshot(player.queue).tracks.isEmpty())
        library.importTrack()
        val catalog = library.snapshot(player.queue)
        assertEquals("all", catalog.page)
        assertTrue(catalog.tracks.single().local)
        assertTrue(catalog.queue.isEmpty())
        assertNull(player.snapshot().track)
    }

    @Test
    fun searchScopesResultsAndQueuesOnlyTheSelectedTrack() {
        val library = DemoLibrary(empty = false)
        val player = DemoPlayer(library)
        val service = library.snapshot(player.queue).providers.indexOf("YouTube Music") + 1L
        library.command("search", "luna parade", service)
        assertEquals("youtube", library.snapshot(player.queue).tracks.single().provider)
        library.command("search", "luna parade", 0)
        val results = library.snapshot(player.queue)
        assertEquals(2, results.tracks.size)
        val selected = results.tracks.last()
        player.command("select", selected.id, 0, results)
        assertEquals(listOf(selected.id), player.queue)
        assertEquals(selected, player.snapshot().track)
    }

    @Test
    fun shuffleAndRequeueKeepTheCurrentTrackAndPosition() {
        val library = DemoLibrary(empty = false)
        val player = DemoPlayer(library)
        val original = player.snapshot()
        val catalog = library.snapshot(player.queue)
        val id = player.queue[1]
        player.command("shuffle", "", 0, catalog)
        repeat(2) { player.command("append", id, 0, catalog) }
        assertEquals(1, player.queue.count { it == id })
        assertEquals(id, player.queue.last())
        assertEquals(original.track, player.snapshot().track)
        assertEquals(original.position, player.snapshot().position)
    }

    @Test
    fun previousRestartsAtFiveSecondsThenReturnsToThePriorTrack() {
        val library = DemoLibrary(empty = false)
        val player = DemoPlayer(library)
        val catalog = library.snapshot(player.queue)
        player.command("select", catalog.tracks[1].id, 0, catalog)
        player.advance(5_000)
        player.command("previous", "", 0, catalog)
        assertEquals(catalog.tracks[1], player.snapshot().track)
        assertEquals(0L, player.snapshot().position)
        player.command("previous", "", 0, catalog)
        assertEquals(catalog.tracks.first(), player.snapshot().track)
    }

    @Test
    fun removingPlaylistEntriesLeavesFavoritesIntact() {
        val library = DemoLibrary(empty = true)
        fun catalog() = library.snapshot(emptyList())
        library.importTrack()
        val id = catalog().tracks.single().id
        library.command("create", "Поездка", 0)
        val playlist = catalog().playlists.single().id
        repeat(2) { library.command("add", id, playlist) }
        library.command("browse", "playlist", playlist)
        library.command("favorite", id, 0)
        assertTrue(catalog().tracks.single().favorite)
        library.command("remove", id, playlist)
        assertTrue(catalog().tracks.isEmpty())
        library.command("browse", "favorites", 0)
        assertEquals(id, catalog().tracks.single().id)
    }

    @Test
    fun pausedDownloadResumesAndBecomesAvailableOffline() {
        val library = DemoLibrary(empty = false)
        fun catalog() = library.snapshot(emptyList())
        val transfer = catalog().transfers.single()
        library.advanceTransfers()
        assertEquals(transfer.bytes, catalog().transfers.single().bytes)
        library.command("resumeDownload", transfer.id, 0)
        assertTrue(library.downloading)
        repeat(100) { library.advanceTransfers() }
        assertFalse(library.downloading)
        library.command("browse", "downloads", 0)
        assertTrue(catalog().tracks.any { it.id == transfer.id && it.local })
    }
}
