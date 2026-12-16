package io.github.saviartache.nightingale.ui

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.Image
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.SecureFlagPolicy
import androidx.core.content.edit
import androidx.core.view.WindowCompat
import io.github.saviartache.nightingale.R

@Composable
internal fun PlatformBack(enabled: Boolean = true, onBack: () -> Unit) {
    BackHandler(enabled, onBack)
}

@Composable
internal fun keyboardNavigation() = rememberUpdatedState(LocalInputModeManager.current.inputMode == InputMode.Keyboard)

@Composable
internal fun LoginDialog(dismiss: () -> Unit) {
    InputDialog(true, dismiss)
}

internal fun dialogProperties(sensitive: Boolean): DialogProperties {
    val policy = if (sensitive) SecureFlagPolicy.SecureOn else SecureFlagPolicy.Inherit
    return DialogProperties(securePolicy = policy)
}

@Composable
internal fun Logo(modifier: Modifier) {
    Image(painterResource(R.drawable.nightingale), null, modifier)
}

@Composable
internal fun appFont(): FontFamily {
    val assets = LocalContext.current.assets
    return remember(assets) { FontFamily(Font("ZedMonoNerdFontMono-Regular.ttf", assets)) }
}

@Composable
internal fun rememberAppearance(): Pair<String?, (String) -> Unit> {
    val context = LocalContext.current
    return remember(context) {
        val prefs = context.getSharedPreferences("appearance", Context.MODE_PRIVATE)
        val save: (String) -> Unit = { name -> prefs.edit { putString("theme", name) } }
        prefs.getString("theme", null) to save
    }
}

@Composable
internal fun SystemBars(dark: Boolean) {
    val view = LocalView.current
    val window = LocalActivity.current?.window
    SideEffect {
        if (window == null) return@SideEffect
        val controller = WindowCompat.getInsetsController(window, view)
        controller.isAppearanceLightStatusBars = !dark
        controller.isAppearanceLightNavigationBars = !dark
    }
}
