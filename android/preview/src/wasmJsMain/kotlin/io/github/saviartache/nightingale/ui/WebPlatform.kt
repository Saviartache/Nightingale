package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.Image
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.window.DialogProperties
import io.github.saviartache.nightingale.Bridge
import kotlinx.browser.window
import nightingale.preview.resources.Res
import nightingale.preview.resources.icon
import nightingale.preview.resources.zed_mono
import org.jetbrains.compose.resources.Font
import org.jetbrains.compose.resources.painterResource
import org.w3c.dom.events.Event
import org.w3c.dom.events.KeyboardEvent

// Browsers can focus the drawer's first button even when opened with the mouse.
@Composable
internal fun keyboardNavigation(): State<Boolean> {
    val keyboard = remember { mutableStateOf(false) }
    DisposableEffect(Unit) {
        val navigate: (Event) -> Unit = { event ->
            if (event is KeyboardEvent && (event.key == "Tab" || event.key.startsWith("Arrow"))) {
                keyboard.value = true
            }
        }
        val point: (Event) -> Unit = { keyboard.value = false }
        window.addEventListener("keydown", navigate, true)
        window.addEventListener("pointerdown", point, true)
        onDispose {
            window.removeEventListener("keydown", navigate, true)
            window.removeEventListener("pointerdown", point, true)
        }
    }
    return keyboard
}

@Composable
internal fun PlatformBack(enabled: Boolean = true, onBack: () -> Unit) {
    val back = rememberUpdatedState(onBack)
    if (!enabled) return
    DisposableEffect(Unit) {
        val listener: (Event) -> Unit = { event ->
            if (event is KeyboardEvent && event.key == "Escape" && !event.defaultPrevented) {
                event.preventDefault()
                back.value()
            }
        }
        window.addEventListener("keydown", listener)
        onDispose { window.removeEventListener("keydown", listener) }
    }
}

@Composable
internal fun Logo(modifier: Modifier) {
    Image(painterResource(Res.drawable.icon), null, modifier)
}

@Composable
internal fun appFont(): FontFamily {
    val font = Font(Res.font.zed_mono)
    return remember(font) { FontFamily(font) }
}

@Composable
internal fun rememberAppearance(): Pair<String?, (String) -> Unit> = remember {
    null to { _: String -> }
}

@Composable
internal fun SystemBars(dark: Boolean) {
    SideEffect {
        window.document.body?.style?.setProperty("color-scheme", if (dark) "dark" else "light")
    }
}

internal fun dialogProperties(sensitive: Boolean) = DialogProperties()

@Composable
internal fun LoginDialog(dismiss: () -> Unit) {
    val lang = LocalLanguage.current
    PanelDialog(lang.yandexMusic, dismiss) {
        Text(lang.pick("В предпросмотре используется демоаккаунт.", "The preview uses a demo account."), color = muted)
        Action(lang.pick("Показать подключённый сервис", "Show connected service")) {
            Bridge.send("login")
            dismiss()
        }
    }
}
