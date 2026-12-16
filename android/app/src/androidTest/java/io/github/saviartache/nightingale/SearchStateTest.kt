package io.github.saviartache.nightingale

import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class SearchStateTest {
    @Test
    fun recreationKeepsQueryAndServiceTogether() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                activity.search.query.edit { append("Ночной джаз") }
                activity.search.service = "SoundCloud"
            }
            scenario.recreate()
            scenario.onActivity { activity ->
                assertEquals("Ночной джаз", activity.search.query.text.toString())
                assertEquals("SoundCloud", activity.search.service)
            }
        }
    }
}
