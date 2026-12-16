package io.github.saviartache.nightingale

import android.accessibilityservice.AccessibilityService
import android.content.ComponentName
import android.content.ContentValues
import android.content.Intent
import android.media.AudioManager
import android.os.Looper
import android.provider.MediaStore
import androidx.lifecycle.Lifecycle
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import io.github.saviartache.nightingale.playback.PlaybackService
import java.io.OutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.UUID
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import org.junit.Assert.assertTrue
import org.junit.runner.RunWith
import org.junit.Test

@SdkSuppress(minSdkVersion = 29)
@RunWith(AndroidJUnit4::class)
class PlaybackTest {
    private val device = InstrumentationRegistry.getInstrumentation()
    private val context = device.targetContext

    @Test
    fun importPlayInBackgroundAndPauseThroughSession() {
        val audio = checkNotNull(context.getSystemService(AudioManager::class.java))
        assertTrue("No audio output on emulator", audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS).isNotEmpty())
        val start = Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val activity = device.startActivitySync(start) as MainActivity
        try {
            runBlocking {
                Bridge.catalog.await("startup") { !it.busy && it.providers.isNotEmpty() }
                val track = importSilence()
                Bridge.send("select", track.id)
                Bridge.playback.await("AAudio playback") {
                    it.track?.id == track.id && it.playing && it.position >= 500
                }

                val lifecycle = onMain { activity.lifecycle.currentStateFlow }
                assertTrue(device.uiAutomation.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME))
                lifecycle.await("activity stopped") { !it.isAtLeast(Lifecycle.State.STARTED) }
                val startPosition = Bridge.playback.value.position
                // Connect the test controller only after playback has progressed without a UI binding.
                val background = Bridge.playback.await("background playback") {
                    it.track?.id == track.id && it.playing && it.position >= startPosition + 750
                }
                pauseThroughSession(track.id)
                val paused = Bridge.playback.await("pause") {
                    it.track?.id == track.id && !it.loading && !it.playing
                }
                assertTrue(paused.position in background.position until paused.duration)
            }
        } finally {
            Bridge.send("pause")
            device.runOnMainSync { activity.finish() }
        }
    }

    private suspend fun importSilence(): Track {
        val resolver = context.contentResolver
        val title = "Nightingale-${UUID.randomUUID()}"
        val info = ContentValues().apply {
            put(MediaStore.Audio.Media.DISPLAY_NAME, "$title.wav")
            put(MediaStore.Audio.Media.MIME_TYPE, "audio/wav")
            put(MediaStore.Audio.Media.IS_PENDING, 1)
        }
        val collection = MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        val uri = checkNotNull(resolver.insert(collection, info))
        try {
            checkNotNull(resolver.openOutputStream(uri)).use(::writeSilence)
            Bridge.import(context, listOf(uri))
            val catalog = Bridge.catalog.await("WAV import") { rows ->
                rows.tracks.any { it.title == title && it.local }
            }
            return catalog.tracks.single { it.title == title }
        } finally {
            resolver.delete(uri, null, null)
        }
    }

    private fun writeSilence(out: OutputStream) {
        val rate = 48_000
        val seconds = 16
        val silence = ByteArray(rate * 2)
        val bytes = seconds * silence.size
        val header = ByteBuffer.allocate(44).order(ByteOrder.LITTLE_ENDIAN)
            .put("RIFF".toByteArray()).putInt(36 + bytes)
            .put("WAVEfmt ".toByteArray()).putInt(16).putShort(1).putShort(1)
            .putInt(rate).putInt(silence.size).putShort(2).putShort(16)
            .put("data".toByteArray()).putInt(bytes)
        out.write(header.array())
        repeat(seconds) { out.write(silence) }
    }

    private fun pauseThroughSession(id: String) {
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val binding = MediaController.Builder(context, token)
            .setApplicationLooper(Looper.getMainLooper()).buildAsync()
        try {
            val controller = binding.get(10, TimeUnit.SECONDS)
            onMain {
                assertTrue(controller.isPlaying && controller.currentMediaItem?.mediaId == id)
                controller.pause()
            }
        } finally {
            device.runOnMainSync { MediaController.releaseFuture(binding) }
        }
    }

    private fun <T> onMain(block: () -> T): T {
        val task = FutureTask { block() }
        device.runOnMainSync(task)
        return task.get()
    }

    private suspend fun <T : Any> StateFlow<T>.await(stage: String, ready: (T) -> Boolean): T =
        withTimeoutOrNull(20_000) { first { ready(it) } }
            ?: throw AssertionError("Timed out waiting for $stage")
}
