package io.github.saviartache.nightingale.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SearchTest {
    private val providers = listOf("SoundCloud", "YouTube Music")

    @Test
    fun emptyGlobalRequestReturnsHomeAndEmptyServiceRequestOpensRecommendations() {
        assertEquals(SearchTarget("browse", "home"), searchTarget("   ", "", providers))
        assertEquals(SearchTarget("search", "", 1), searchTarget("", "SoundCloud", providers))
    }

    @Test
    fun searchUsesTheCurrentProviderOrderAndReservesZeroForAllServices() {
        val query = "Трек"
        assertEquals(SearchTarget("search", query), searchTarget("  $query ", "", providers))
        assertEquals(SearchTarget("search", query, 2), searchTarget(query, "YouTube Music", providers))
        assertEquals(SearchTarget("search", query, 1), searchTarget(query, "YouTube Music", providers.reversed()))
    }

    @Test
    fun disabledServiceDoesNotForwardQueriesToOtherProviders() {
        assertNull(searchTarget("Название трека", "Яндекс Музыка", providers))
    }

    @Test
    fun pastedUrlsOnlyReachTheLinkResolver() {
        for (link in listOf("https://example.org/song.mp3", "http://example.org", "//example.org")) {
            assertEquals(SearchTarget("link", link), searchTarget(" $link ", "SoundCloud", providers))
        }
    }
}
