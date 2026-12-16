package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.material3.Surface as MaterialSurface
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.saviartache.nightingale.Bridge
import io.github.saviartache.nightingale.Catalog
import io.github.saviartache.nightingale.Language
import io.github.saviartache.nightingale.LocalizedMessage
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch

internal enum class Panel { Catalog, Library, Queue, Settings }

internal val LocalLanguage = staticCompositionLocalOf { Language.Ru }

@Composable
internal fun Nightingale(search: Search, onImport: () -> Unit) {
    val language by Bridge.language.collectAsStateWithLifecycle()
    CompositionLocalProvider(LocalLanguage provides language) {
        PlayerScreen(search, onImport)
    }
}

@Composable
private fun PlayerScreen(search: Search, onImport: () -> Unit) {
    val language = rememberUpdatedState(LocalLanguage.current)
    val catalog by Bridge.catalog.collectAsStateWithLifecycle()
    val playback = Bridge.playback.collectAsStateWithLifecycle()
    val current by remember { derivedStateOf { playback.value.track } }
    val playing by remember { derivedStateOf { playback.value.playing || playback.value.loading } }
    var expanded by rememberSaveable { mutableStateOf(false) }
    var panel by rememberSaveable { mutableStateOf(Panel.Catalog) }
    val full = expanded && current != null
    val messages = remember { SnackbarHostState() }
    LaunchedEffect(messages) {
        Bridge.messages.collectLatest { messages.showSnackbar(NoticeText(it, language)) }
    }
    AppTheme(full) { theme ->
        Box(
            Modifier.fillMaxSize().background(if (full) Night else colors.background)
                .windowInsetsPadding(WindowInsets.safeDrawing),
            contentAlignment = Alignment.BottomCenter,
        ) {
            if (full) {
                PlatformBack { expanded = false }
                NowPlaying(playback.value, catalog, collapse = { expanded = false }) {
                    expanded = false
                    panel = Panel.Queue
                }
            } else {
                Browser(catalog, panel, { panel = it }, search, theme, onImport) { open, back ->
                    val keyboard = WindowInsets.ime.getBottom(LocalDensity.current) > 0
                    Column(
                        Modifier.fillMaxSize().padding(12.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        SearchBar(search, catalog.providers, open, onImport) {
                            panel = Panel.Catalog
                        }
                        Box(Modifier.weight(1f)) {
                            when (panel) {
                                Panel.Library -> Library(catalog) { panel = Panel.Catalog }
                                Panel.Settings -> Settings(catalog, playback.value, theme)
                                else -> Tracks(
                                    catalog, panel == Panel.Queue, current?.id, playing, search, back, onImport,
                                )
                            }
                        }
                        if (!keyboard && current != null) {
                            MiniPlayer(playback.value) { expanded = true }
                        }
                    }
                }
            }
            SnackbarHost(messages) { Notice(it) }
        }
    }
}

private class NoticeText(
    private val notice: LocalizedMessage,
    private val language: State<Language>,
) : SnackbarVisuals {
    override val message get() = notice.text(language.value)
    override val duration = SnackbarDuration.Short
    override val actionLabel: String? = null
    override val withDismissAction = false
}

@Composable
private fun Notice(data: SnackbarData) {
    MaterialSurface(
        modifier = Modifier.padding(12.dp).widthIn(max = 600.dp),
        shape = Surface,
        color = colors.onSurface,
        contentColor = colors.surface,
        shadowElevation = 4.dp,
    ) {
        Row(
            Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                data.visuals.message, Modifier.weight(1f).padding(vertical = 12.dp),
                maxLines = 4, overflow = TextOverflow.Ellipsis,
            )
            Tool(Glyph.CLOSE, LocalLanguage.current.dismiss, Face.Content, onClick = data::dismiss)
        }
    }
}

@Composable
private fun Browser(
    catalog: Catalog,
    panel: Panel,
    onPanel: (Panel) -> Unit,
    search: Search,
    theme: () -> Unit,
    onImport: () -> Unit,
    body: @Composable (open: (() -> Unit)?, back: (() -> Unit)?) -> Unit,
) {
    val drawer = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    val focus = LocalFocusManager.current
    val navigate: (Panel, String?) -> Unit = { target, page ->
        focus.clearFocus()
        if (drawer.isOpen) scope.launch { drawer.close() }
        if (page != null) {
            search.reset()
            Bridge.send("browse", page)
        }
        onPanel(target)
    }
    val back: (() -> Unit)? = when {
        panel != Panel.Catalog -> ({ onPanel(Panel.Catalog) })
        catalog.page == "playlist" -> ({ navigate(Panel.Library, "home") })
        catalog.page != "home" -> ({ navigate(Panel.Catalog, "home") })
        else -> null
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth >= 720.dp
        PlatformBack(!wide && drawer.isOpen || back != null) {
            if (!wide && drawer.isOpen) scope.launch { drawer.close() } else back?.invoke()
        }
        val menu: @Composable () -> Unit = { Sidebar(catalog, panel, navigate, theme, onImport) }
        if (wide) {
            Row {
                menu()
                Box(Modifier.weight(1f)) { body(null, back) }
            }
        } else {
            val sheetWidth = minOf(maxWidth, 268.dp)
            val hiddenOffset = with(LocalDensity.current) { -sheetWidth.roundToPx() }
            // Off-screen controls must not take focus from the catalog.
            val visible by remember(drawer, hiddenOffset) {
                derivedStateOf { drawer.isOpen || drawer.currentOffset > hiddenOffset }
            }
            ModalNavigationDrawer(
                drawerState = drawer,
                drawerContent = {
                    ModalDrawerSheet(
                        drawerContainerColor = colors.background,
                        windowInsets = WindowInsets(0, 0, 0, 0),
                        modifier = Modifier.width(sheetWidth).fillMaxHeight(),
                        drawerShape = Surface,
                    ) { if (visible) menu() }
                },
            ) {
                body({
                    focus.clearFocus()
                    scope.launch { drawer.open() }
                }, back)
            }
        }
    }
}
