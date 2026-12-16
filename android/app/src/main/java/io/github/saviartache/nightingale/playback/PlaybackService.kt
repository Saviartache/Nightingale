package io.github.saviartache.nightingale.playback

import android.app.PendingIntent
import android.content.Intent
import android.os.Build
import androidx.annotation.OptIn
import androidx.core.content.ContextCompat
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import io.github.saviartache.nightingale.Bridge
import io.github.saviartache.nightingale.MainActivity
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@OptIn(UnstableApi::class)
class PlaybackService : MediaSessionService() {
    private val scope = MainScope()
    private lateinit var focus: PlaybackFocus
    private lateinit var player: RustPlayer
    private lateinit var session: MediaSession

    override fun onCreate() {
        super.onCreate()
        focus = PlaybackFocus(this)
        player = RustPlayer(focus::pause)
        val launch = Intent(this, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        session = MediaSession.Builder(this, player)
            .setSessionActivity(PendingIntent.getActivity(this, 0, launch, PendingIntent.FLAG_IMMUTABLE))
            .build()
        addSession(session)
        scope.launch {
            Bridge.playback.collect { playback ->
                player.publish(playback)
                if (Build.VERSION.SDK_INT < 35 || isPlaybackOngoing || !(playback.playing || playback.loading)) {
                    focus.update(playback)
                }
            }
        }
        scope.launch {
            Bridge.playback.map { it.track?.artwork }.distinctUntilChanged().collectLatest { path ->
                if (path == null) return@collectLatest
                val bytes = withContext(Dispatchers.IO) { notificationArtwork(filesDir, path) }
                if (bytes != null) player.setCover(path, bytes)
            }
        }
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession = session

    // On Android 15+ the app may resume from a background notification after its
    // foreground-service timeout. Keep the Rust output muted until promotion.
    override fun onUpdateNotificationAsync(session: MediaSession, startInForegroundRequired: Boolean) =
        super.onUpdateNotificationAsync(session, startInForegroundRequired).also { update ->
            if (Build.VERSION.SDK_INT >= 35 && startInForegroundRequired) {
                update.addListener({
                    if (scope.isActive) {
                        if (isPlaybackOngoing) focus.update(Bridge.playback.value) else focus.pause()
                    }
                }, ContextCompat.getMainExecutor(this))
            }
        }

    override fun onTaskRemoved(rootIntent: Intent?) {
        // A track may be buffering between two songs while the task is dismissed.
        if (!isPlaybackOngoing || !player.playWhenReady) pauseAllPlayersAndStopSelf()
    }

    override fun onDestroy() {
        scope.cancel()
        focus.close()
        val playback = Bridge.playback.value
        if (playback.playing || playback.loading) Bridge.send("pause")
        player.release()
        session.release()
        super.onDestroy()
    }
}
