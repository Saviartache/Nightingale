package io.github.saviartache.nightingale.ui

import android.content.Context
import android.widget.Toast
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import io.github.saviartache.nightingale.Bridge

@Stable
internal class Search : ViewModel() {
    val query = TextFieldState()
    var service by mutableStateOf("")

    fun reset() {
        query.clearText()
        service = ""
    }

    fun submit(context: Context, providers: List<String>) {
        val target = searchTarget(query.text.toString(), service, providers)
        if (target == null) {
            Toast.makeText(context, "Сервис недоступен. Выберите другой.", Toast.LENGTH_SHORT).show()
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
    val context = LocalContext.current
    val focus = LocalFocusManager.current
    val submit = {
        focus.clearFocus()
        onSearch()
        search.submit(context, providers)
    }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        if (open != null) Tool(Glyph.MENU, "Меню", onClick = open)
        Box(Modifier.weight(1f)) {
            EntryField(
                search.query,
                search.service.ifEmpty { "Поиск или ссылка" },
                search = true, submit = submit,
            )
        }
        Tool(Glyph.SEARCH, "Найти", onClick = submit)
        Tool(Glyph.FOLDER, "Импорт файлов", Face.Primary) {
            focus.clearFocus()
            onImport()
        }
    }
}

@Composable
internal fun SourcePicker(providers: List<String>, search: Search, refresh: Boolean) {
    val context = LocalContext.current
    var expanded by remember { mutableStateOf(false) }
    val current = search.service
    Box {
        PickerButton(current.ifEmpty { "Все сервисы" }) { expanded = true }
        PickerMenu(expanded, { expanded = false }) {
            for (provider in listOf("") + providers) {
                MenuRow(
                    if (current == provider) Glyph.CHECK else Glyph.SEARCH,
                    provider.ifEmpty { "Все сервисы" }, current == provider,
                ) {
                    search.service = provider
                    expanded = false
                    if (refresh) search.submit(context, providers)
                }
            }
        }
    }
}

@Composable
internal fun PickerMenu(expanded: Boolean, dismiss: () -> Unit, content: @Composable () -> Unit) {
    DropdownMenu(
        expanded, onDismissRequest = dismiss,
        modifier = Modifier.width(240.dp).heightIn(max = 180.dp).background(colors.surface),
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
                ).padding(horizontal = 10.dp, vertical = 6.dp),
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
