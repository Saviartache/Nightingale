package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.BasicSecureTextField
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldDecorator
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.TextObfuscationMode
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.maxLengthReject
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import io.github.saviartache.nightingale.Bridge
import io.github.saviartache.nightingale.LocalizedMessage

@Stable
internal class Search : ViewModel() {
    val query = TextFieldState()
    var service by mutableStateOf("")

    fun reset() {
        query.clearText()
        service = ""
    }

    fun submit(providers: List<String>) {
        val target = searchTarget(query.text.toString(), service, providers)
        if (target == null) {
            Bridge.notice(LocalizedMessage("Сервис недоступен. Выберите другой.", "Service unavailable. Choose another."))
        } else {
            Bridge.send(target.action, target.value, target.index)
        }
    }
}

internal data class SearchTarget(val action: String, val value: String, val index: Long = 0)

internal fun searchTarget(input: String, service: String, providers: List<String>): SearchTarget? {
    val text = input.trim()
    if ("//" in text) return SearchTarget("link", text)
    if (service.isEmpty()) {
        return if (text.isEmpty()) SearchTarget("browse", "home") else SearchTarget("search", text)
    }
    // A disconnected account must not silently broaden a private query to all services.
    val index = providers.indexOf(service)
    return if (index < 0) null else SearchTarget("search", text, index + 1L)
}

@Composable
internal fun SearchBar(
    search: Search,
    providers: List<String>,
    open: (() -> Unit)?,
    onImport: () -> Unit,
    onSearch: () -> Unit,
) {
    val lang = LocalLanguage.current
    val focus = LocalFocusManager.current
    val submit = {
        focus.clearFocus()
        onSearch()
        search.submit(providers)
    }
    Row(
        Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (open != null) Tool(Glyph.MENU, lang.menu, onClick = open)
        BoxWithConstraints(Modifier.weight(1f)) {
            val hint = if (maxWidth < 196.dp) lang.shortSearchHint else lang.searchHint
            EntryField(
                search.query,
                lang.provider(search.service).ifEmpty { hint },
                search = true, submit = submit,
            )
        }
        Tool(Glyph.SEARCH, lang.find, onClick = submit)
        Tool(Glyph.FOLDER, lang.importFiles, Face.Primary) {
            focus.clearFocus()
            onImport()
        }
    }
}

@Composable
internal fun SourcePicker(providers: List<String>, search: Search, refresh: Boolean) {
    val lang = LocalLanguage.current
    var expanded by remember { mutableStateOf(false) }
    val current = search.service
    Box {
        PickerButton(lang.provider(current).ifEmpty { lang.allServices }) { expanded = true }
        PickerMenu(expanded, { expanded = false }) {
            for (provider in listOf("") + providers) {
                MenuRow(
                    if (current == provider) Glyph.CHECK else Glyph.SEARCH,
                    lang.provider(provider).ifEmpty { lang.allServices }, current == provider,
                ) {
                    search.service = provider
                    expanded = false
                    if (refresh) search.submit(providers)
                }
            }
        }
    }
}

@Composable
internal fun PickerMenu(expanded: Boolean, dismiss: () -> Unit, width: Dp = 240.dp, content: @Composable () -> Unit) {
    DropdownMenu(
        expanded, onDismissRequest = dismiss,
        modifier = Modifier.width(width).heightIn(max = 180.dp),
        shape = Surface, containerColor = colors.surface,
    ) { content() }
}

@Composable
internal fun EntryField(
    state: TextFieldState,
    hint: String,
    search: Boolean = false,
    secret: Boolean = false,
    submit: () -> Unit,
) {
    var focused by remember { mutableStateOf(false) }
    val action = if (search) ImeAction.Search else ImeAction.Done
    val modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)
        .onFocusChanged { focused = it.isFocused }
        .semantics { contentDescription = hint }
    val style = LocalTextStyle.current.copy(color = colors.onSurface)
    val cursor = SolidColor(colors.primary)
    val decoration = TextFieldDecorator { input ->
        Box(
            Modifier.padding(vertical = 4.dp)
                .background(colors.surface, Control)
                .border(
                    if (focused) 2.dp else 1.dp,
                    if (focused) colors.primary else colors.outline, Control,
                ).padding(horizontal = 12.dp, vertical = 6.dp),
            contentAlignment = Alignment.CenterStart,
        ) {
            if (state.text.isEmpty()) Label(hint, tint = muted)
            input()
        }
    }
    if (secret) {
        BasicSecureTextField(
            state, modifier, textStyle = style, cursorBrush = cursor, decorator = decoration,
            inputTransformation = InputTransformation.maxLengthReject(4096),
            onKeyboardAction = { submit() }, textObfuscationMode = TextObfuscationMode.Hidden,
        )
    } else {
        BasicTextField(
            state, modifier, textStyle = style, cursorBrush = cursor, decorator = decoration,
            inputTransformation = InputTransformation.maxLengthReject(if (search) 2048 else 256),
            lineLimits = TextFieldLineLimits.SingleLine,
            keyboardOptions = KeyboardOptions(imeAction = action), onKeyboardAction = { submit() },
        )
    }
}
