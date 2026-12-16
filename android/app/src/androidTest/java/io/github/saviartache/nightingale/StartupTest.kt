package io.github.saviartache.nightingale

import android.content.Intent
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.util.UUID
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class StartupTest {
    @Test
    fun launchAndRoundTripPlaylistThroughNativeDatabase() {
        val device = InstrumentationRegistry.getInstrumentation()
        val start = Intent(device.targetContext, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val activity = device.startActivitySync(start)
        try {
            runBlocking {
                withTimeout(30_000) {
                    Bridge.catalog.first { !it.busy && it.providers.isNotEmpty() && it.presets.isNotEmpty() }
                    assertFalse(Bridge.playback.value.playing)
                    val name = "Музыка ${UUID.randomUUID()}"
                    Bridge.send("create", name)
                    val state = Bridge.catalog.first { c -> c.playlists.any { it.name == name } }
                    val id = state.playlists.single { it.name == name }.id
                    Bridge.send("delete", number = id)
                    Bridge.catalog.first { c -> c.playlists.none { it.id == id } }
                }
            }
        } finally {
            device.runOnMainSync { activity.finish() }
        }
    }
}
