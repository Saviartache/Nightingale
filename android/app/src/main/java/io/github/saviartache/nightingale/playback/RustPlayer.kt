package io.github.saviartache.nightingale.playback

import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import io.github.saviartache.nightingale.Bridge
import io.github.saviartache.nightingale.Playback
import io.github.saviartache.nightingale.Track
import kotlin.math.abs

@OptIn(UnstableApi::class)
internal class RustPlayer(private val pauseAudio: (Boolean) -> Unit) : SimpleBasePlayer(Looper.getMainLooper()) {
    private val baseCommands = Player.Commands.Builder().addAll(
        Player.COMMAND_RELEASE, Player.COMMAND_GET_CURRENT_MEDIA_ITEM, Player.COMMAND_GET_TIMELINE,
        Player.COMMAND_GET_METADATA, Player.COMMAND_GET_AUDIO_ATTRIBUTES,
    ).build()
    private var published = SimpleBasePlayer.State.Builder().setAvailableCommands(baseCommands).build()
    private var current = Playback()
    private var cover: ByteArray? = null
    private var started = false

    override fun getState(): SimpleBasePlayer.State = published

    fun publish(value: Playback) {
        val previous = current
        current = value
        if (previous.track?.artwork != value.track?.artwork) cover = null
        if (value.track == null) started = false
        else if (value.playing || value.loading) started = true
        // Media3 extrapolates position locally. Avoid rebuilding its timeline for every PCM tick.
        if (value.copy(position = previous.position) == previous &&
            abs(currentPosition - value.position) <= if (isPlaying) 500L else 0L
        ) return
        refresh()
    }

    fun setCover(path: String, data: ByteArray) {
        if (path != current.track?.artwork) return
        cover = data
        refresh()
    }

    private fun refresh() {
        val track = current.track
        published = if (track == null) {
            SimpleBasePlayer.State.Builder().setAvailableCommands(baseCommands).build()
        } else {
            playbackState(track)
        }
        invalidateState()
    }

    private fun playbackState(track: Track): SimpleBasePlayer.State {
        val duration = current.duration.takeIf { it > 0 } ?: track.duration
        val durationUs = if (duration in 1..Long.MAX_VALUE / 1_000) duration * 1_000 else C.TIME_UNSET
        val metadata = MediaMetadata.Builder()
            .setTitle(track.title.take(512))
            .setArtist(track.artist.take(512))
            .setAlbumTitle(track.album.take(512))
            .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
            .apply { cover?.let { setArtworkData(it, MediaMetadata.PICTURE_TYPE_FRONT_COVER) } }
            .build()
        val item = MediaItem.Builder().setMediaId(track.id).setMediaMetadata(metadata).build()
        val data = SimpleBasePlayer.MediaItemData.Builder(track.id).setMediaItem(item)
            .setDurationUs(durationUs).setIsSeekable(durationUs != C.TIME_UNSET).build()
        return SimpleBasePlayer.State.Builder()
            .setPlaylist(listOf(data))
            .setContentPositionMs(current.position.coerceAtLeast(0))
            .setPlayWhenReady(current.playing || current.loading, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
            .setPlaybackState(when {
                !started -> Player.STATE_IDLE
                current.loading -> Player.STATE_BUFFERING
                else -> Player.STATE_READY
            })
            .setIsLoading(current.loading)
            .setPlaybackParameters(PlaybackParameters(current.speed))
            .setRepeatMode(when (current.repeat) {
                1 -> Player.REPEAT_MODE_ALL
                2 -> Player.REPEAT_MODE_ONE
                else -> Player.REPEAT_MODE_OFF
            })
            .setShuffleModeEnabled(current.shuffle)
            .setAvailableCommands(commands(durationUs != C.TIME_UNSET))
            .build()
    }

    private fun commands(seekable: Boolean): Player.Commands = baseCommands.buildUpon()
        .addAll(
            Player.COMMAND_PLAY_PAUSE, Player.COMMAND_STOP, Player.COMMAND_SEEK_TO_PREVIOUS,
            Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
        )
        .addIf(Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM, seekable)
        .addIf(Player.COMMAND_SEEK_TO_NEXT, current.next)
        .addIf(Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM, current.next)
        .build()

    override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
        if (playWhenReady) Bridge.send("play") else pauseAudio(false)
        return Futures.immediateVoidFuture()
    }

    override fun handleStop(): ListenableFuture<*> {
        pauseAudio(true)
        return Futures.immediateVoidFuture()
    }

    override fun handleRelease(): ListenableFuture<*> = Futures.immediateVoidFuture()

    override fun handleSeek(mediaItemIndex: Int, positionMs: Long, seekCommand: Int): ListenableFuture<*> {
        // Rust owns the queue, shuffle order and previous-track restart threshold.
        when {
            seekCommand == Player.COMMAND_SEEK_TO_NEXT || seekCommand == Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM ->
                Bridge.send("next")
            seekCommand == Player.COMMAND_SEEK_TO_PREVIOUS || seekCommand == Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM ->
                Bridge.send("previous")
            seekCommand == Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM ->
                Bridge.send("seek", number = positionMs.coerceIn(0, duration.coerceAtLeast(0)))
            else -> return Futures.immediateFailedFuture<Void>(
                UnsupportedOperationException("Unsupported seek command"),
            )
        }
        return Futures.immediateVoidFuture()
    }
}
