package io.github.saviartache.nightingale

import android.content.Context
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class LanguageTest {
    @Test
    fun languageIsSavedWithoutChangingTheCurrentSearch() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val original = Bridge.language.value
            try {
                scenario.onActivity { activity ->
                    activity.search.query.edit { append("Ночной джаз") }
                    activity.search.service = "Яндекс Музыка"
                    Bridge.setLanguage(Language.En)
                    assertEquals("Yandex Music", Bridge.language.value.provider(activity.search.service))
                }
                scenario.recreate()
                scenario.onActivity { activity ->
                    val prefs = activity.getSharedPreferences("appearance", Context.MODE_PRIVATE)
                    assertEquals("en", prefs.getString("language", null))
                    assertEquals(Language.En, Bridge.language.value)
                    assertEquals("Ночной джаз", activity.search.query.text.toString())
                    assertEquals("Яндекс Музыка", activity.search.service)
                    Bridge.setLanguage(Language.Ru)
                    assertEquals("ru", prefs.getString("language", null))
                    assertEquals("Яндекс Музыка", Bridge.language.value.provider(activity.search.service))
                }
            } finally {
                scenario.onActivity { Bridge.setLanguage(original) }
            }
        }
    }
}
