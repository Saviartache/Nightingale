package io.github.saviartache.nightingale

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ImportTest {
    @Test
    fun displayNameCannotSelectAnotherDirectory() {
        assertEquals(".._.._title_.mp3", importName("../..\\title:.mp3"))
        assertEquals("Тест.flac", importName(" Тест.flac "))
        assertNull(importName(".."))
        assertNull(importName("я".repeat(128)))
    }
}
