package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.HorizontalDivider
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import io.github.saviartache.nightingale.Bridge
import io.github.saviartache.nightingale.Catalog
import io.github.saviartache.nightingale.Track

@Composable
internal fun TrackRow(
    track: Track,
    active: Boolean,
    playing: Boolean,
    queue: Boolean,
    catalog: Catalog,
    compact: Boolean,
) {
    val play = {
        when {
            active -> Bridge.send(if (playing) "pause" else "play")
            queue -> Bridge.send("jump", track.id)
            else -> Bridge.send("select", track.id)
        }
    }
    val lang = LocalLanguage.current
    val action = if (playing) lang.pause else lang.listen
    Row(Modifier.fillMaxWidth().heightIn(min = 64.dp), verticalAlignment = Alignment.CenterVertically) {
        Tool(
            if (playing) Glyph.PAUSE else Glyph.PLAY, "$action · ${track.title}",
            if (active) Face.Primary else Face.Neutral, onClick = play,
        )
        Row(
            Modifier.weight(1f).clip(Control)
                .clickable(onClickLabel = action, role = Role.Button, onClick = play)
                .heightIn(min = 56.dp).padding(horizontal = 6.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val duration = if (track.duration > 0) clock(track.duration) else null
            if (compact) {
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Cover(track.artwork, Modifier.size(36.dp))
                    if (duration != null) Label(duration, size = 11, tint = muted)
                }
            } else {
                Cover(track.artwork, Modifier.size(40.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Label(track.title, tint = if (active) colors.primary else colors.onSurface)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    ProviderMark(track)
                    Label(track.artist.ifBlank { track.album }, Modifier.weight(1f), 12, muted)
                }
            }
            if (!compact && duration != null) Label(duration, size = 11, tint = muted)
        }
        Tool(
            Glyph.STAR, if (track.favorite) lang.unfavorite else lang.favorite,
            if (track.favorite) Face.Primary else Face.Neutral,
        ) { Bridge.send("favorite", track.id) }
        TrackMenu(catalog, track, queue)
    }
}

@Composable
private fun TrackMenu(catalog: Catalog, track: Track, queue: Boolean) {
    val lang = LocalLanguage.current
    var menu by remember(track.id) { mutableStateOf(false) }
    var add by remember(track.id) { mutableStateOf(false) }
    fun perform(action: String, number: Long = 0L) {
        menu = false
        Bridge.send(action, track.id, number)
    }
    Box {
        Tool(Glyph.MORE, "${lang.actions} · ${track.title}") { menu = true }
        DropdownMenu(
            expanded = menu, onDismissRequest = { menu = false },
            modifier = Modifier.width(264.dp), shape = Surface, containerColor = colors.surface,
        ) {
            Column(
                Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Label(track.title, size = 15)
                val detail = listOf(track.artist, track.album).filter(String::isNotBlank).joinToString(" · ")
                if (detail.isNotEmpty()) Label(detail, size = 12, tint = muted)
                if (track.quality.isNotBlank()) Label(lang.quality(track.quality), size = 11, tint = muted)
            }
            HorizontalDivider(Modifier.padding(horizontal = 16.dp, vertical = 4.dp), color = colors.outline)
            if (!queue) MenuRow(Glyph.PLUS, lang.append) { perform("append") }
            MenuRow(Glyph.ADD_PLAYLIST, lang.addToPlaylist) {
                menu = false
                add = true
            }
            if (!track.local && track.provider in catalog.downloadable && catalog.transfers.none { it.id == track.id }) {
                MenuRow(Glyph.DOWNLOAD, lang.download) { perform("download") }
            }
            if (catalog.page == "playlist" && !queue) {
                MenuRow(Glyph.DELETE, lang.removeFromPlaylist) { perform("remove", catalog.playlist) }
            }
        }
    }
    if (add) AddToPlaylist(catalog.playlists, track.id) { add = false }
}

private class Badge(val name: String, val symbol: Int, val accent: Color)

private val badges = mapOf(
    "local" to Badge("Файл", 0xF0223, Color(0xFF009070)),
    "direct" to Badge("HTTPS", Glyph.LINK, Color(0xFF2A6EE0)),
    "youtube" to Badge("YouTube", 0xF05C3, Color(0xFFEB1B37)),
    "hitmo" to Badge("Hitmo", 0xF025, Color(0xFF627C9A)),
    "soundcloud" to Badge("SoundCloud", 0xF1BE, Color(0xFFFF5500)),
    "yandex" to Badge("Яндекс", 0xF06C4, Color(0xFFFFBE00)),
    "zaycev" to Badge("Zaycev.net", 0xF0907, Color(0xFF3E8BDA)),
    "spotify" to Badge("Spotify", 0xF1BC, Color(0xFF1ED760)),
)

@Composable
internal fun ProviderMark(track: Track, full: Boolean = false) {
    val service = track.service
    val badge = if (service != null) {
        remember(service.name, service.icon, service.rgb) {
            Badge(service.name, service.icon, Color(0xFF000000L or service.rgb.toLong()))
        }
    } else badges[track.provider] ?: return
    val ink = colors.onSurface.copy(alpha = .60f).compositeOver(badge.accent)
    Row(
        Modifier.background(badge.accent.copy(alpha = .10f), Control)
            .border(1.dp, badge.accent.copy(alpha = .22f), Control).padding(horizontal = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Mark(badge.symbol, 20, ink)
        if (full) Label(LocalLanguage.current.provider(badge.name), size = 11, tint = ink)
    }
}
