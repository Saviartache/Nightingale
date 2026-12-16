import androidx.compose.runtime.remember
import androidx.compose.ui.window.ComposeViewport
import io.github.saviartache.nightingale.Bridge
import io.github.saviartache.nightingale.ui.Nightingale
import io.github.saviartache.nightingale.ui.Search
import kotlinx.browser.window

fun main() {
    if (window.location.search == "?empty") Bridge.reset(empty = true)
    ComposeViewport(configure = { fontFallbackUrl = null }) {
        Nightingale(remember { Search() }, Bridge::demoImport)
    }
}
