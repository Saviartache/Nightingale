package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.saviartache.nightingale.Bridge
import io.github.saviartache.nightingale.Catalog

@Composable
internal fun Sidebar(
    catalog: Catalog,
    panel: Panel,
    navigate: (Panel, String?) -> Unit,
    theme: () -> Unit,
    onImport: () -> Unit,
) {
    val lang = LocalLanguage.current
    val page = catalog.page.takeIf { panel == Panel.Catalog }
    Column(
        Modifier.widthIn(max = 268.dp).fillMaxHeight().padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Logo(Modifier.padding(8.dp).size(28.dp))
            Label("Nightingale", Modifier.weight(1f), size = 17)
            Tool(Glyph.THEME, lang.changeTheme, onClick = theme)
        }
        LazyColumn(Modifier.weight(1f)) {
            item {
                MenuRow(Glyph.HOME, lang.home, page == "home") { navigate(Panel.Catalog, "home") }
                MenuRow(Glyph.NOTE, lang.allTracks, page == "all") { navigate(Panel.Catalog, "all") }
                MenuRow(Glyph.LIBRARY, lang.library, panel == Panel.Library) { navigate(Panel.Library, null) }
                MenuRow(Glyph.STAR, lang.favorites, page == "favorites") { navigate(Panel.Catalog, "favorites") }
                Section(lang.player)
                MenuRow(Glyph.HISTORY, lang.history, page == "history") { navigate(Panel.Catalog, "history") }
                MenuRow(Glyph.QUEUE, lang.queue, panel == Panel.Queue, catalog.queue.size) {
                    navigate(Panel.Queue, null)
                }
                Section(lang.onDevice)
                MenuRow(Glyph.DOWNLOADS, lang.downloads, page == "downloads", catalog.transfers.size) {
                    navigate(Panel.Catalog, "downloads")
                }
                MenuRow(Glyph.FOLDER, lang.importFiles) {
                    navigate(Panel.Catalog, "all")
                    onImport()
                }
                if (catalog.playlists.isNotEmpty()) Section(lang.playlists)
            }
            items(catalog.playlists, key = { it.id }) { playlist ->
                MenuRow(Glyph.PLAYLIST, playlist.name, page == "playlist" && catalog.playlist == playlist.id) {
                    navigate(Panel.Catalog, null)
                    Bridge.send("browse", "playlist", playlist.id)
                }
            }
        }
        MenuRow(Glyph.SETTINGS, lang.settings, panel == Panel.Settings) { navigate(Panel.Settings, null) }
    }
}

@Composable
internal fun Section(name: String) {
    Label(name, Modifier.padding(start = 12.dp, top = 14.dp, bottom = 4.dp), size = 12, tint = muted)
}

@Composable
internal fun MenuRow(
    symbol: Int,
    name: String,
    active: Boolean = false,
    count: Int = 0,
    onClick: () -> Unit,
) {
    val tint = if (active) colors.primary else colors.onSurface
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(Control)
            .background(if (active && symbol != Glyph.CHECK) tint.copy(alpha = .10f) else Color.Transparent)
            .semantics { selected = active }
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Mark(symbol, tint = tint)
        Label(name, Modifier.weight(1f), tint = tint)
        if (count > 0) Label(count.toString(), size = 12, tint = colors.primary)
    }
}
