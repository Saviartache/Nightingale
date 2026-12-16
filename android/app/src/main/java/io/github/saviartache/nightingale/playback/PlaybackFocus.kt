package io.github.saviartache.nightingale.playback

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.PowerManager
import android.widget.Toast
import androidx.core.content.ContextCompat
import io.github.saviartache.nightingale.Bridge
import io.github.saviartache.nightingale.Playback

internal class PlaybackFocus(private val context: Context) {
    private val audio = checkNotNull(context.getSystemService(AudioManager::class.java))
    private val wake = checkNotNull(context.getSystemService(PowerManager::class.java))
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Nightingale:PreparingAudio")
        .apply { setReferenceCounted(false) }
    private val attributes = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
        .build()
    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) pause()
        }
    }

    private var request: AudioFocusRequest? = null
    private var interruption: FocusInterruption? = null
    private var preparing = false

    fun update(playback: Playback) {
        val id = playback.track?.id
        val active = id != null && (playback.playing || playback.loading)
        if (interruption?.keepMuted(id, active) == true) return
        if (interruption != null || !active) close()
        if (!active) return
        if (request == null && !acquire()) {
            pause()
            Toast.makeText(context, "Звук занят другим приложением", Toast.LENGTH_SHORT).show()
            return
        }
        prepare(playback.loading)
    }

    private fun acquire(): Boolean {
        lateinit var candidate: AudioFocusRequest
        candidate = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(attributes)
            .setOnAudioFocusChangeListener { change ->
                if (candidate === request) onFocusChange(change)
            }
            .build()
        if (audio.requestAudioFocus(candidate) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
            return false
        }
        request = candidate
        ContextCompat.registerReceiver(
            context, receiver, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        Bridge.send("focus", number = 100)
        return true
    }

    private fun onFocusChange(change: Int) {
        when (change) {
            AudioManager.AUDIOFOCUS_LOSS -> pause()
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> {
                if (interruption == null) Bridge.send("focus", number = 20)
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                val playback = Bridge.playback.value
                val track = playback.track
                if (interruption == null && track != null && (playback.playing || playback.loading)) {
                    prepare(false)
                    interruption = FocusInterruption(track.id, temporary = true)
                    Bridge.send("focus", number = 0)
                    Bridge.send("pause")
                }
            }
            AudioManager.AUDIOFOCUS_GAIN -> {
                val resume = interruption
                if (resume != null && !resume.canResume(Bridge.playback.value.track?.id)) {
                    close()
                    return
                }
                interruption = null
                Bridge.send("focus", number = 100)
                if (resume != null) Bridge.send("play")
            }
        }
    }

    fun pause(stop: Boolean = false) {
        close()
        val playback = Bridge.playback.value
        val track = playback.track
        if (track != null && (playback.playing || playback.loading)) {
            interruption = FocusInterruption(track.id, temporary = false)
        }
        Bridge.send(if (stop) "stop" else "pause")
    }

    private fun prepare(loading: Boolean) {
        if (preparing == loading) return
        preparing = loading
        // Android holds its own audio wake lock once the device starts rendering.
        if (loading) wake.acquire(30_000L) else if (wake.isHeld) wake.release()
    }

    fun close() {
        interruption = null
        prepare(false)
        val previous = request ?: return
        request = null
        Bridge.send("focus", number = 0)
        context.unregisterReceiver(receiver)
        audio.abandonAudioFocusRequest(previous)
    }
}
