package io.github.saviartache.nightingale.playback

internal class FocusInterruption(private val track: String, private val temporary: Boolean) {
    private var awaitingPause = true

    fun keepMuted(id: String?, active: Boolean): Boolean {
        if (id != track) return false
        // A position update can arrive between requesting a pause and the Rust acknowledgment.
        if (active) return awaitingPause
        awaitingPause = false
        return temporary
    }

    fun canResume(id: String?): Boolean = temporary && id == track
}
