package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import io.github.saviartache.nightingale.Bridge
import io.github.saviartache.nightingale.Catalog
import io.github.saviartache.nightingale.Playlist
import io.github.saviartache.nightingale.Transfer

@Composable
internal fun Library(catalog: Catalog, open: () -> Unit) {
    val lang = LocalLanguage.current
    var create by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf<Playlist?>(null) }
    Column {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Label(lang.myPlaylists, Modifier.weight(1f).padding(start = 4.dp), size = 20)
            Tool(Glyph.ADD_PLAYLIST, lang.newPlaylist, Face.Primary) { create = true }
        }
        HorizontalDivider(Modifier.padding(vertical = 8.dp), color = colors.outline)
        if (catalog.playlists.isEmpty()) {
            MenuRow(Glyph.PLUS, lang.firstPlaylist) { create = true }
        }
        LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            items(catalog.playlists, key = { it.id }) { playlist ->
                Row(Modifier.fillMaxWidth().card(), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.weight(1f)) {
                        MenuRow(Glyph.PLAYLIST, playlist.name) {
                            Bridge.send("browse", "playlist", playlist.id)
                            open()
                        }
                    }
                    Tool(Glyph.DELETE, lang.deletePlaylist) { deleting = playlist }
                }
            }
        }
    }
    if (create) InputDialog(false) { create = false }
    deleting?.let {
        Confirm(lang.confirmDelete, lang.pick("«${it.name}»", "“${it.name}”"), lang.delete, { deleting = null }) {
            Bridge.send("delete", number = it.id)
        }
    }
}

@Composable
internal fun AddToPlaylist(playlists: List<Playlist>, track: String, dismiss: () -> Unit) {
    val lang = LocalLanguage.current
    var create by remember { mutableStateOf(false) }
    PanelDialog(lang.addToPlaylist, dismiss) {
        LazyColumn(Modifier.heightIn(max = 180.dp)) {
            items(playlists, key = { it.id }) {
                MenuRow(Glyph.PLAYLIST, it.name) {
                    Bridge.send("add", track, it.id)
                    dismiss()
                }
            }
        }
        MenuRow(Glyph.ADD_PLAYLIST, lang.newPlaylist) { create = true }
    }
    if (create) InputDialog(false) { create = false }
}

@Composable
internal fun Download(item: Transfer) {
    val lang = LocalLanguage.current
    val status = when (item.state) {
        "running" -> lang.downloading
        "queued" -> lang.queued
        "paused" -> lang.paused
        else -> lang.error
    }
    val paused = item.state == "paused" || item.state == "failed"
    Row(Modifier.fillMaxWidth().heightIn(min = 64.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Label(item.title)
            Label("$status · ${item.bytes / 1024} ${lang.kib}", size = 12, tint = muted)
            if (item.total > 0) {
                LinearProgressIndicator(
                    progress = { (item.bytes.toFloat() / item.total).coerceIn(0f, 1f) },
                    modifier = Modifier.fillMaxWidth(), trackColor = colors.outline,
                )
            }
        }
        Tool(if (paused) Glyph.PLAY else Glyph.PAUSE, if (paused) lang.resume else lang.pauseDownload) {
            Bridge.send(if (paused) "resumeDownload" else "pauseDownload", item.id)
        }
        Tool(Glyph.CLOSE, lang.cancelDownload) { Bridge.send("cancelDownload", item.id) }
    }
}
