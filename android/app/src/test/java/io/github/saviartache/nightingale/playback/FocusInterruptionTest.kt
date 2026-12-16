package io.github.saviartache.nightingale.playback

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FocusInterruptionTest {
    @Test
    fun lateProgressCannotReacquireFocusBeforePause() {
        val loss = FocusInterruption("one", temporary = false)
        assertTrue(loss.keepMuted("one", active = true))
        assertFalse(loss.keepMuted("one", active = false))
        assertFalse(loss.canResume("one"))
    }

    @Test
    fun temporaryLossPreservesResumeAcrossPausedUpdates() {
        val loss = FocusInterruption("one", temporary = true)
        assertTrue(loss.keepMuted("one", active = true))
        assertTrue(loss.keepMuted("one", active = false))
        assertTrue(loss.keepMuted("one", active = false))
        assertTrue(loss.canResume("one"))
    }

    @Test
    fun manualPlayAfterPauseRequestsFreshFocus() {
        val loss = FocusInterruption("one", temporary = true)
        assertTrue(loss.keepMuted("one", active = false))
        assertFalse(loss.keepMuted("one", active = true))
    }

    @Test
    fun automaticResumeCannotStartAnotherTrackOrAnEmptyQueue() {
        val loss = FocusInterruption("one", temporary = true)
        assertFalse(loss.canResume(null))
        assertFalse(loss.canResume("two"))
        assertFalse(loss.keepMuted("two", active = true))
    }
}
