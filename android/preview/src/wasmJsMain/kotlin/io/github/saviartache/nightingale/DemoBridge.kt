package io.github.saviartache.nightingale

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

internal object Bridge {
    private val scope = CoroutineScope(Dispatchers.Default)
    private var timer: Job? = null
    private var library = DemoLibrary(empty = false)
    private var player = DemoPlayer(library)
    private val rows = MutableStateFlow(library.snapshot(player.queue))
    private val current = MutableStateFlow(player.snapshot())
    private val notices = MutableSharedFlow<String>(
        extraBufferCapacity = 1, onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )

    val catalog = rows.asStateFlow()
    val playback = current.asStateFlow()
    val messages = notices.asSharedFlow()

    fun notice(message: String) {
        notices.tryEmit(message)
    }

    fun reset(empty: Boolean) {
        timer?.cancel()
        timer = null
        library = DemoLibrary(empty)
        player = DemoPlayer(library)
        refresh()
    }

    fun demoImport() {
        notice(library.importTrack())
        refresh()
    }

    fun send(action: String, value: String = "", number: Long = 0L) {
        val message = when (action) {
            "select", "append", "jump", "clear", "play", "pause", "stop", "next", "previous",
            "seek", "speed", "preset", "repeat", "shuffle" ->
                player.command(action, value, number, rows.value)
            else -> library.command(action, value, number)
        }
        if (action == "logout") player.discardUnavailable()
        message?.let(::notice)
        refresh()
    }

    private fun refresh() {
        rows.value = library.snapshot(player.queue)
        current.value = player.snapshot()
        if (!player.playing && !library.downloading) {
            timer?.cancel()
            timer = null
        } else if (timer?.isActive != true) {
            timer = scope.launch {
                while (player.playing || library.downloading) {
                    delay(250)
                    val previous = current.value.track?.id
                    val transferring = library.downloading
                    player.advance(250)
                    if (transferring) library.advanceTransfers()
                    current.value = player.snapshot()
                    if (transferring || previous != current.value.track?.id) {
                        rows.value = library.snapshot(player.queue)
                    }
                }
            }
        }
    }
}
