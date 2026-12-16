package io.github.saviartache.nightingale

import kotlin.math.roundToLong
import kotlin.random.Random

internal class DemoPlayer(private val library: DemoLibrary) {
    private var order = DemoMusic.tracks.take(6).mapNotNull { library.get(it.id)?.id }
    var queue = order
        private set
    private val initial = queue.firstOrNull()?.let(library::get)
    private var state = Playback(
        track = initial,
        position = if (initial == null) 0 else 82_000,
        duration = initial?.duration ?: 0,
    )
    val playing get() = state.playing

    fun snapshot(): Playback {
        val current = state.track?.id?.let(library::get)
        val index = current?.let { queue.indexOf(it.id) } ?: -1
        val next = index >= 0 && queue.size > 1 && (index < queue.lastIndex || state.repeat == 1)
        state = state.copy(track = current, next = next)
        return state
    }

    private fun switch(id: String?, play: Boolean) {
        val track = id?.let(library::get)
        state = state.copy(
            track = track, playing = play && track != null,
            position = 0, duration = track?.duration ?: 0,
        )
        if (play && track != null) library.remember(track.id)
    }

    fun discardUnavailable() {
        order = order.filter { library.get(it) != null }
        queue = queue.filter { library.get(it) != null }
        val current = state.track ?: return
        if (current.id !in queue) switch(queue.firstOrNull(), false)
    }

    private fun arrange(current: String?) {
        queue = if (state.shuffle && current != null) {
            listOf(current) + order.filterNot { it == current }.shuffled(Random(47))
        } else order
    }

    private fun select(id: String, catalog: Catalog) {
        if (catalog.tracks.none { it.id == id }) return
        order = if (catalog.page == "search") listOf(id) else catalog.tracks.map { it.id }
        arrange(id)
        switch(id, true)
    }

    private fun append(id: String): LocalizedMessage? {
        if (library.get(id) == null) return null
        if (state.track?.id == id) return LocalizedMessage("Этот трек уже выбран", "This track is already selected")
        order = (order - id) + id
        queue = (queue - id) + id
        if (state.track == null) switch(id, false)
        return LocalizedMessage("Добавлено в очередь", "Added to queue")
    }

    private fun step(forward: Boolean, ended: Boolean = false) {
        val current = state.track ?: return
        val index = queue.indexOf(current.id)
        val destination = when {
            !forward && state.position >= 5_000 -> current.id
            ended && state.repeat == 2 -> current.id
            forward && index < queue.lastIndex -> queue[index + 1]
            !forward && index > 0 -> queue[index - 1]
            state.repeat == 1 -> if (forward) queue.first() else queue.last()
            !forward -> current.id
            else -> null
        }
        if (destination != null) switch(destination, state.playing)
        else if (ended) switch(current.id, false)
    }

    fun advance(milliseconds: Long) {
        if (!playing) return
        val next = state.position + (milliseconds * state.speed).roundToLong()
        if (next >= state.duration) step(forward = true, ended = true)
        else state = state.copy(position = next)
    }

    fun command(action: String, value: String, number: Long, catalog: Catalog): LocalizedMessage? {
        when (action) {
            "select" -> select(value, catalog)
            "append" -> return append(value)
            "jump" -> if (value in queue) switch(value, true)
            "clear" -> {
                order = emptyList()
                queue = emptyList()
                switch(null, false)
            }
            "play" -> state.track?.let {
                library.remember(it.id)
                state = state.copy(playing = true)
            }
            "pause", "stop" -> state = state.copy(playing = false)
            "next", "previous" -> step(action == "next")
            "seek" -> state = state.copy(position = number.coerceIn(0, state.duration))
            "speed" -> state = state.copy(speed = number.coerceIn(50, 200) / 100f)
            "preset" -> if (value.isEmpty() || value in catalog.presets) state = state.copy(preset = value)
            "repeat" -> state = state.copy(repeat = (state.repeat + 1) % 3)
            "shuffle" -> {
                state = state.copy(shuffle = !state.shuffle)
                arrange(state.track?.id)
            }
        }
        return null
    }
}
