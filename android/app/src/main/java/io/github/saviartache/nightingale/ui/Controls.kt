package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt

// ZedMono Nerd Font code points used by the desktop player.
internal object Glyph {
    const val HOME = 0xF02DC
    const val LIBRARY = 0xF0333
    const val STAR = 0xF04CE
    const val HISTORY = 0xF02DA
    const val QUEUE = 0xF0CA
    const val PLAYLIST = 0xF0CB8
    const val ADD_PLAYLIST = 0xF0412
    const val DOWNLOADS = 0xF0162
    const val SETTINGS = 0xF0493
    const val THEME = 0xF050E
    const val NOTE = 0xF0387
    const val PLAY = 0xF040A
    const val PAUSE = 0xF03E4
    const val PREVIOUS = 0xF04AE
    const val NEXT = 0xF04AD
    const val SHUFFLE = 0xF049D
    const val REPEAT = 0xF0456
    const val REPEAT_ONE = 0xF0458
    const val SEARCH = 0xF002
    const val MENU = 0xF0C9
    const val FOLDER = 0xF07C
    const val MORE = 0xF142
    const val PLUS = 0xF067
    const val DOWNLOAD = 0xF019
    const val CLOSE = 0xF00D
    const val DELETE = 0xF1F8
    const val DOWN = 0xF078
    const val BACK = 0xF060
    const val SLIDERS = 0xF1DE
    const val CHECK = 0xF00C
    const val LINK = 0xF0C1
}

private fun glyphText(symbol: Int): String {
    if (symbol <= Char.MAX_VALUE.code) return symbol.toChar().toString()
    val supplementary = symbol - 0x10000
    val high = Char.MIN_HIGH_SURROGATE + (supplementary ushr 10)
    val low = Char.MIN_LOW_SURROGATE + (supplementary and 0x3FF)
    return "$high$low"
}

@Composable
internal fun Mark(symbol: Int, size: Int = 30, tint: Color = colors.onSurface) {
    val scale = when (symbol) {
        Glyph.PLAY -> .8f
        Glyph.PAUSE, Glyph.DELETE -> .86f
        Glyph.REPEAT, Glyph.REPEAT_ONE -> .9f
        else -> 1f
    }
    val em = (size * scale).dp
    val font = with(LocalDensity.current) { em.toSp() }
    // Ink centers above the baseline in ZedMono's 1000-unit em.
    val center = if (symbol == Glyph.DOWN) .309f else .342f
    Text(
        remember(symbol) { glyphText(symbol) },
        Modifier.clearAndSetSemantics {}.layout { measurable, constraints ->
            val glyph = measurable.measure(constraints)
            val y = glyph.height / 2f + em.toPx() * center - glyph[FirstBaseline]
            layout(glyph.width, glyph.height) { glyph.place(0, y.roundToInt()) }
        },
        fontSize = font, lineHeight = font, color = tint,
        maxLines = 1, overflow = TextOverflow.Visible,
    )
}

@Composable
internal fun Label(
    text: String,
    modifier: Modifier = Modifier,
    size: Int = 14,
    tint: Color = colors.onSurface,
    maxLines: Int = 1,
) {
    Text(text, modifier, tint, fontSize = size.sp, maxLines = maxLines, overflow = TextOverflow.Ellipsis)
}

internal enum class Face { Tool, Content, Neutral, Primary, White, Selected }

@Composable
internal fun Tool(
    symbol: Int,
    label: String,
    face: Face = Face.Tool,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    val ink = when (face) {
        Face.Primary -> colors.onPrimary
        Face.Selected -> colors.primary
        Face.White -> Night
        Face.Neutral -> colors.onSurface
        Face.Content -> LocalContentColor.current
        Face.Tool -> muted
    }
    val surface = when (face) {
        Face.Primary -> Modifier.primary()
        Face.White -> Modifier.background(Color.White, Control)
        Face.Neutral -> Modifier.background(ink.copy(alpha = .05f), Control)
            .border(1.dp, ink.copy(alpha = .12f), Control)
        Face.Selected -> Modifier.background(ink.copy(alpha = .16f), Control)
        Face.Tool, Face.Content -> Modifier
    }
    val large = face == Face.White
    Box(
        Modifier.size(if (large) 56.dp else 48.dp).clip(Control)
            .semantics { contentDescription = label }
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .alpha(if (enabled) 1f else .45f),
        contentAlignment = Alignment.Center,
    ) {
        Box(surface.size(if (large) 48.dp else 36.dp), contentAlignment = Alignment.Center) {
            Mark(symbol, if (large) 40 else 32, ink)
        }
    }
}

internal fun clock(ms: Long): String {
    val seconds = ms.coerceAtLeast(0) / 1000
    return "${seconds / 60}:${(seconds % 60).toString().padStart(2, '0')}"
}
