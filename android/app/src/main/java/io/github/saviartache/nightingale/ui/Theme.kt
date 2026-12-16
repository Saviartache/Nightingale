package io.github.saviartache.nightingale.ui

import android.content.Context
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.edit
import androidx.core.view.WindowCompat

internal val Control = RoundedCornerShape(4.dp)
internal val Surface = RoundedCornerShape(8.dp)
internal val Night = Color(0xFF0B0D19)
internal val colors: ColorScheme
    @Composable get() = MaterialTheme.colorScheme
internal val muted: Color
    @Composable get() = colors.onSurfaceVariant

// Keep in sync with the UI kit's ThemeType order and card_tones.
private enum class Palette(val accent: Color) {
    LightBlue(Color(0xFF2E5B82)),
    LightGreen(Color(0xFF2E7D5C)),
    LightOrange(Color(0xFFE65F2B)),
    LightPurple(Color(0xFF7C3AED)),
    Dark(Color(0xFF7678ED));

    fun scheme() = if (this == Dark) {
        darkColorScheme(
            primary = accent, onPrimary = Color(0xFF121214),
            background = Color(0xFF121214), onBackground = Color(0xFFE2E4E9),
            surface = Color(0xFF22252B), onSurface = Color(0xFFE2E4E9),
            onSurfaceVariant = Color(0xA0E2E4E9), outline = Color(0xFF31353F),
            error = Color(0xFFF87171),
        )
    } else {
        lightColorScheme(
            primary = accent, onPrimary = if (this == LightOrange) Color(0xFF1C1E21) else Color.White,
            background = Color(0xFFF4F5F8), onBackground = Color(0xFF1C1E21),
            surface = Color.White, onSurface = Color(0xFF1C1E21),
            onSurfaceVariant = Color(0xAA1C1E21), outline = Color(0xFFE2E4E9),
            error = Color(0xFFA83E3E),
        )
    }
}

@Composable
internal fun AppTheme(expanded: Boolean, content: @Composable (() -> Unit) -> Unit) {
    val context = LocalContext.current
    val prefs = remember(context) { context.getSharedPreferences("appearance", Context.MODE_PRIVATE) }
    var selected by remember(prefs) {
        val name = prefs.getString("theme", null)
        mutableStateOf(Palette.entries.find { it.name == name } ?: Palette.LightBlue)
    }
    val palette = if (expanded) Palette.Dark else selected
    val scheme = remember(palette) { palette.scheme() }
    val typography = remember(context.assets) {
        val font = FontFamily(Font("ZedMonoNerdFontMono-Regular.ttf", context.assets))
        val body = TextStyle(fontFamily = font, fontSize = 14.sp, letterSpacing = 0.sp)
        Typography(bodyLarge = body, bodyMedium = body, labelLarge = body, titleMedium = body)
    }
    val view = LocalView.current
    val window = LocalActivity.current?.window
    SideEffect {
        if (window == null) return@SideEffect
        val controller = WindowCompat.getInsetsController(window, view)
        controller.isAppearanceLightStatusBars = palette != Palette.Dark
        controller.isAppearanceLightNavigationBars = palette != Palette.Dark
    }
    MaterialTheme(colorScheme = scheme, typography = typography) {
        content {
            selected = Palette.entries[(selected.ordinal + 1) % Palette.entries.size]
            prefs.edit { putString("theme", selected.name) }
        }
    }
}

@Composable
internal fun Modifier.card() = background(colors.surface, Surface).border(1.dp, colors.outline, Surface)

@Composable
internal fun Modifier.primary(): Modifier {
    val color = colors.primary
    val fill = remember(color) {
        Brush.horizontalGradient(
            0f to color.copy(alpha = .62f), .12f to color.copy(alpha = .6656f),
            .28f to color.copy(alpha = .7264f), .48f to color.copy(alpha = .8176f),
            .68f to color.copy(alpha = .9088f), .86f to color, 1f to color,
        )
    }
    return background(fill, Control).border(1.dp, color.copy(alpha = .38f), Control)
}
