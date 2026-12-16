package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.saviartache.nightingale.Bridge
import io.github.saviartache.nightingale.Catalog
import io.github.saviartache.nightingale.Track

@Composable
internal fun Tracks(
    catalog: Catalog,
    queue: Boolean,
    current: String?,
    playing: Boolean,
    search: Search,
    back: (() -> Unit)?,
    onImport: () -> Unit,
) {
    val page = if (queue) "queue" else catalog.page
    val rows = if (queue) catalog.queue else catalog.tracks
    val busy = !queue && catalog.busy
    val more = !queue && catalog.more
    val transfers = page == "downloads" && catalog.transfers.isNotEmpty()
    val compact = LocalWindowInfo.current.containerDpSize.width < 360.dp
    Column(Modifier.fillMaxSize()) {
        Header(catalog, page, rows.firstOrNull(), search, back)
        HorizontalDivider(Modifier.padding(vertical = 8.dp), color = colors.outline)
        if (rows.isEmpty() && !busy && !transfers && !more) {
            Empty(page, onImport)
            return@Column
        }
        key(page, catalog.playlist) {
            LazyColumn(Modifier.fillMaxSize()) {
                if (transfers) {
                    items(catalog.transfers) { Download(it) }
                    if (rows.isNotEmpty()) item { Section("Скачано") }
                }
                items(rows) { track ->
                    val active = current == track.id
                    TrackRow(track, active, active && playing, queue, catalog, compact)
                }
                if (more) {
                    item {
                        LaunchedEffect(rows.size, busy) {
                            if (!busy) Bridge.send("more")
                        }
                        if (!busy) {
                            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                                Tool(Glyph.DOWN, "Загрузить ещё", Face.Neutral) { Bridge.send("more") }
                            }
                        }
                    }
                }
                if (busy) items(if (rows.isEmpty()) 6 else 3) { Placeholder() }
            }
        }
    }
}

@Composable
private fun Header(
    catalog: Catalog,
    page: String,
    first: Track?,
    search: Search,
    back: (() -> Unit)?,
) {
    val title = when (page) {
        "favorites" -> "Избранное"
        "history" -> "Недавно слушали"
        "downloads" -> "Загрузки"
        "playlist" -> catalog.playlists.find { it.id == catalog.playlist }?.name ?: "Плейлист"
        "queue" -> "Очередь"
        "search" -> "Поиск"
        else -> "Всё"
    }
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (back != null) Tool(Glyph.BACK, "Назад", onClick = back)
        Label(title, Modifier.weight(1f).padding(start = 4.dp), size = 20)
        if ((page == "home" || page == "search") && catalog.providers.isNotEmpty()) {
            SourcePicker(catalog.providers, search, page == "search")
        }
        when {
            page == "queue" && first != null -> {
                Label(catalog.queue.size.toString(), size = 12, tint = muted)
                Tool(Glyph.DELETE, "Очистить очередь") { Bridge.send("clear") }
            }
            catalog.busy && page != "queue" -> {
                CircularProgressIndicator(Modifier.padding(14.dp).size(20.dp), strokeWidth = 2.dp)
            }
            first != null -> Tool(Glyph.PLAY, "Слушать с начала", Face.Primary) {
                Bridge.send("select", first.id)
            }
        }
    }
}

@Composable
private fun Empty(page: String, onImport: () -> Unit) {
    val (title, hint) = when (page) {
        "queue" -> "Очередь пуста" to "Выберите трек или добавьте его через меню."
        "search" -> "Нет совпадений" to "Попробуйте другое название трека или исполнителя."
        "downloads" -> "Нет загрузок" to "Скачанные треки можно слушать без интернета."
        "favorites" -> "Нет избранных треков" to "Нажмите звезду рядом с названием трека."
        "history" -> "История пуста" to "Здесь появятся прослушанные треки."
        "playlist" -> "Плейлист пуст" to "Добавьте треки через меню рядом с названием."
        else -> "Nightingale" to "Найдите музыку, вставьте ссылку или откройте файлы на устройстве."
    }
    Column(
        Modifier.fillMaxSize().padding(horizontal = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterVertically),
    ) {
        if (page == "home") Logo(Modifier.size(72.dp))
        Text(title, fontSize = 20.sp, color = colors.onSurface, textAlign = TextAlign.Center)
        Text(hint, fontSize = 13.sp, color = muted, textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = 320.dp))
        if (page == "home") Action("Открыть файлы", onClick = onImport)
    }
}

@Composable
private fun Placeholder() {
    val shade = colors.onSurface.copy(alpha = .08f)
    Row(
        Modifier.fillMaxWidth().height(64.dp).padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Spacer(Modifier.size(36.dp).background(shade, Control))
        Spacer(Modifier.size(40.dp).background(shade, Control))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Spacer(Modifier.fillMaxWidth(.8f).height(14.dp).background(shade, Control))
            Spacer(Modifier.fillMaxWidth(.5f).height(12.dp).background(shade, Control))
        }
    }
}
