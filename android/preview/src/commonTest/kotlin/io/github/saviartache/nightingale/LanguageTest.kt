package io.github.saviartache.nightingale

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class LanguageTest {
    @Test
    fun storedCodesRoundTripAndUnknownCodesKeepTheRussianDefault() {
        assertEquals(Language.Ru, Language.from(null))
        assertEquals(Language.Ru, Language.from("xx"))
        assertEquals(listOf("en", "ru"), Language.entries.map { it.code })
        for (language in Language.entries) assertEquals(language, Language.from(language.code))
        assertEquals("Settings", Language.En.settings)
        assertEquals("Настройки", Language.Ru.settings)
    }

    @Test
    fun displayLabelsKeepTheOriginalSelectionAndTrackNames() {
        val library = DemoLibrary(empty = true)
        val added = library.importTrack()
        val title = library.snapshot(emptyList()).tracks.single().title
        assertEquals("Added · $title", added.text(Language.En))
        assertEquals("Добавлено · $title", added.text(Language.Ru))
        assertEquals("Yandex Music", Language.En.provider("Яндекс Музыка"))
        assertEquals("AAC · 128 kbps", Language.En.quality("AAC · 128 кбит/с"))
        assertEquals("FLAC · 44 100 Гц", Language.Ru.quality("FLAC · 44 100 Hz"))
        assertEquals("FLAC · 44 100 Hz", Language.En.quality("FLAC · 44 100 Гц"))
        for (preset in DemoMusic.presets) {
            assertEquals(preset, Language.Ru.preset(preset))
            assertFalse(Language.En.preset(preset).any { it in 'А'..'я' })
        }
        val player = DemoPlayer(library)
        val catalog = library.snapshot(player.queue)
        player.command("preset", "Рок", 0, catalog)
        assertEquals("Rock", Language.En.preset(player.snapshot().preset))
        assertEquals("Рок", player.snapshot().preset)
    }

    @Test
    fun emptyHintsAndAudioLabelsAreAvailableInBothLanguages() {
        for (page in listOf("home", "all", "queue", "playlist", "favorites", "downloads", "history", "search")) {
            val (title, hint) = Language.En.emptyPage(page)
            assertTrue(title.isNotBlank() && hint.isNotBlank())
            assertFalse((title + hint).any { it in 'А'..'я' })
            assertTrue(Language.Ru.emptyPage(page).second.any { it in 'А'..'я' })
        }
        assertEquals("Off", Language.En.preset(""))
        assertEquals("Выключен", Language.Ru.preset(""))
    }
}
