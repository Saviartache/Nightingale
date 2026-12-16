package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.saviartache.nightingale.Bridge
import io.github.saviartache.nightingale.Catalog
import io.github.saviartache.nightingale.Language
import io.github.saviartache.nightingale.Playback
import kotlin.math.roundToLong

@Composable
internal fun Settings(catalog: Catalog, player: Playback, theme: () -> Unit) {
    val lang = LocalLanguage.current
    var login by remember { mutableStateOf(false) }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Label(lang.settings, Modifier.padding(vertical = 10.dp), size = 20)
        Column(Modifier.fillMaxWidth().card()) {
            LanguagePicker(lang)
            MenuRow(Glyph.THEME, lang.changeTheme, onClick = theme)
        }
        Section(lang.playback)
        AudioSettings(player, catalog.presets, Modifier.fillMaxWidth().card().padding(16.dp))
        Section(lang.services)
        Column(Modifier.fillMaxWidth().card()) {
            val action = if (catalog.yandex) lang.signOut else lang.signIn
            MenuRow(0xF06C4, "${lang.yandexMusic} · $action") {
                if (catalog.yandex) Bridge.send("logout") else login = true
            }
        }
    }
    if (login) LoginDialog { login = false }
}

@Composable
private fun LanguagePicker(current: Language) {
    var expanded by remember { mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, end = 8.dp, top = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Label(current.language, Modifier.weight(1f))
        Box {
            PickerButton(current.label) { expanded = true }
            PickerMenu(expanded, { expanded = false }, width = 168.dp) {
                for (language in Language.entries) {
                    val active = language == current
                    MenuRow(if (active) Glyph.CHECK else Glyph.SETTINGS, language.label, active) {
                        expanded = false
                        Bridge.setLanguage(language)
                    }
                }
            }
        }
    }
}

@Composable
internal fun AudioSettings(player: Playback, presets: List<String>, modifier: Modifier = Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Equalizer(player.preset, presets)
        HorizontalDivider(color = colors.outline)
        PlaybackSpeed(player.speed)
    }
}

@Composable
private fun Equalizer(current: String, presets: List<String>) {
    val lang = LocalLanguage.current
    var expanded by remember { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Label(lang.equalizer)
        BoxWithConstraints {
            PickerButton(lang.preset(current), fullWidth = true) { expanded = true }
            PickerMenu(expanded, { expanded = false }, width = minOf(maxWidth, 380.dp)) {
                for (preset in listOf("") + presets) {
                    val active = current == preset
                    MenuRow(if (active) Glyph.CHECK else Glyph.SLIDERS, lang.preset(preset), active) {
                        expanded = false
                        Bridge.send("preset", preset)
                    }
                }
            }
        }
    }
}

@Composable
private fun PlaybackSpeed(current: Float) {
    val lang = LocalLanguage.current
    var speed by remember { mutableStateOf<Float?>(null) }
    val value = speed ?: current
    Column {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Label(lang.speed, Modifier.weight(1f))
            Label("${(value * 100).roundToLong()} %", tint = colors.primary)
        }
        Rail(lang.speed, value, .5f..2f, steps = 29, change = { speed = it }) {
            speed?.let { Bridge.send("speed", number = (it * 100).roundToLong()) }
            speed = null
        }
    }
}

@Composable
internal fun Rail(
    description: String,
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    modifier: Modifier = Modifier,
    steps: Int = 0,
    change: (Float) -> Unit,
    commit: () -> Unit,
) {
    val state = remember(steps, range) { SliderState(value, steps, range) }
    state.value = value.coerceIn(range)
    Slider(
        state = state, onValueChange = change, onValueChangeFinished = commit,
        modifier = modifier.semantics { contentDescription = description },
        thumb = { Spacer(Modifier.size(13.dp).background(colors.primary, CircleShape)) },
        track = {
            val fraction = (value - range.start) / (range.endInclusive - range.start)
            Box(Modifier.fillMaxWidth().height(4.dp).background(colors.onSurface.copy(alpha = .14f), Control)) {
                Spacer(Modifier.fillMaxHeight().fillMaxWidth(fraction.coerceIn(0f, 1f)).background(colors.primary, Control))
            }
        },
    )
}
