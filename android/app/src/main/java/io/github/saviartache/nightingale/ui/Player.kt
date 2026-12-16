package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import io.github.saviartache.nightingale.Bridge
import io.github.saviartache.nightingale.Catalog
import io.github.saviartache.nightingale.Playback
import kotlin.math.roundToLong

@Composable
internal fun MiniPlayer(player: Playback, expand: () -> Unit) {
    val track = player.track ?: return
    Column(Modifier.fillMaxWidth().card().padding(10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Row(
                Modifier.weight(1f).clip(Control)
                    .clickable(onClickLabel = LocalLanguage.current.expand, role = Role.Button, onClick = expand)
                    .heightIn(min = 48.dp).padding(4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Cover(track.artwork, Modifier.size(44.dp))
                Titles(player, false)
            }
            Transport(player, false)
        }
        val duration = player.duration.takeIf { it > 0 } ?: track.duration
        if (duration > 0) {
            val progress = player.position.toFloat() / duration
            Box(Modifier.fillMaxWidth().padding(top = 5.dp).height(3.dp).background(colors.outline, Control)) {
                Spacer(Modifier.fillMaxHeight().fillMaxWidth(progress.coerceIn(0f, 1f)).background(colors.primary, Control))
            }
        }
    }
}

@Composable
private fun Titles(player: Playback, big: Boolean) {
    val track = player.track ?: return
    val detail = if (player.loading) LocalLanguage.current.connecting else track.artist.ifEmpty { track.album }
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Label(track.title, size = if (big) 21 else 14)
        if (detail.isNotEmpty()) Label(detail, size = if (big) 16 else 12, tint = muted)
    }
}

@Composable
private fun Transport(player: Playback, full: Boolean) {
    val lang = LocalLanguage.current
    if (full) {
        Tool(
            Glyph.SHUFFLE, if (player.shuffle) lang.stopShuffle else lang.shuffle,
            if (player.shuffle) Face.Selected else Face.Tool,
        ) { Bridge.send("shuffle") }
    }
    Tool(Glyph.PREVIOUS, lang.previous) { Bridge.send("previous") }
    val playing = player.playing || player.loading
    Tool(
        if (playing) Glyph.PAUSE else Glyph.PLAY, if (playing) lang.pause else lang.play,
        if (full) Face.White else Face.Primary,
    ) { Bridge.send(if (playing) "pause" else "play") }
    Tool(Glyph.NEXT, lang.next, enabled = player.next) { Bridge.send("next") }
    if (full) {
        val label = when (player.repeat) {
            1 -> lang.repeatQueue
            2 -> lang.repeatTrack
            else -> lang.repeatOff
        }
        Tool(
            if (player.repeat == 2) Glyph.REPEAT_ONE else Glyph.REPEAT, label,
            if (player.repeat != 0) Face.Selected else Face.Tool,
        ) { Bridge.send("repeat") }
    }
}

@Composable
internal fun NowPlaying(player: Playback, catalog: Catalog, collapse: () -> Unit, queue: () -> Unit) {
    val track = player.track ?: return
    val lang = LocalLanguage.current
    var settings by remember { mutableStateOf(false) }
    val shade = remember {
        Brush.verticalGradient(0f to Night, .42f to Color(0xFF24243D), 1f to Night)
    }
    Column(
        Modifier.fillMaxSize().background(shade).padding(horizontal = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Row(
            Modifier.fillMaxWidth().padding(vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Tool(Glyph.DOWN, lang.collapse, onClick = collapse)
            Label(lang.nowPlaying, Modifier.weight(1f), 17)
            Tool(Glyph.SLIDERS, lang.soundSettings) { settings = true }
            Tool(Glyph.QUEUE, lang.queue, onClick = queue)
        }
        BoxWithConstraints(Modifier.weight(1f).widthIn(max = 1024.dp).fillMaxWidth()) {
            val landscape = maxWidth > maxHeight && maxWidth >= 540.dp
            if (landscape) {
                val edge = minOf(maxWidth * .42f, maxHeight - 24.dp)
                Row(
                    Modifier.fillMaxSize(),
                    horizontalArrangement = Arrangement.spacedBy(20.dp, Alignment.CenterHorizontally),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (edge > 24.dp) Cover(track.artwork, Modifier.size(edge).shadow(12.dp, Surface), true)
                    Controls(player, Modifier.widthIn(max = 480.dp).verticalScroll(rememberScrollState()))
                }
            } else {
                Column(
                    Modifier.fillMaxSize(),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Box(Modifier.weight(1f).padding(18.dp), contentAlignment = Alignment.Center) {
                        Cover(track.artwork, Modifier.aspectRatio(1f).shadow(12.dp, Surface), true)
                    }
                    Controls(player, Modifier.widthIn(max = 580.dp).padding(horizontal = 8.dp, vertical = 18.dp))
                }
            }
        }
    }
    if (settings) {
        PanelDialog(lang.sound, { settings = false }) {
            AudioSettings(player, catalog.presets, Modifier.verticalScroll(rememberScrollState()))
        }
    }
}

@Composable
private fun Controls(player: Playback, modifier: Modifier) {
    val track = player.track ?: return
    val lang = LocalLanguage.current
    val quality = remember(lang, track.quality) { lang.quality(track.quality) }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titles(player, true)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ProviderMark(track, full = true)
            Label(quality, size = 12, tint = muted)
        }
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceEvenly,
        ) { Transport(player, true) }
        val duration = player.duration.takeIf { it > 0 } ?: track.duration
        var target by remember(track.id) { mutableStateOf<Float?>(null) }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Label(clock(target?.roundToLong() ?: player.position), size = 12)
            if (duration > 0) {
                Rail(
                    lang.seek, target ?: player.position.toFloat(), 0f..duration.toFloat(),
                    Modifier.weight(1f), change = { target = it },
                ) {
                    target?.let { Bridge.send("seek", number = it.roundToLong()) }
                    target = null
                }
                Label(clock(duration), size = 12)
            }
        }
    }
}
