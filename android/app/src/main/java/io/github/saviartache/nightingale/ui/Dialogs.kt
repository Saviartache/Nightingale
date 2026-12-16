package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import io.github.saviartache.nightingale.Bridge

@Composable
internal fun Action(text: String, enabled: Boolean = true, onClick: () -> Unit) {
    Box(
        Modifier.heightIn(min = 48.dp).clip(Control)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .alpha(if (enabled) 1f else .45f).padding(vertical = 5.dp).primary()
            .padding(horizontal = 14.dp, vertical = 7.dp),
        contentAlignment = Alignment.Center,
    ) { Text(text, color = colors.onPrimary) }
}

@Composable
internal fun PickerButton(text: String, fullWidth: Boolean = false, onClick: () -> Unit) {
    val width = if (fullWidth) Modifier.fillMaxWidth() else Modifier.widthIn(max = 164.dp)
    Row(
        width.heightIn(min = 48.dp).clip(Surface)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(vertical = 4.dp).card().padding(horizontal = 14.dp, vertical = 7.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Label(text, Modifier.weight(1f, fill = fullWidth), size = if (fullWidth) 14 else 12)
        Mark(Glyph.DOWN, 18, muted)
    }
}

@Composable
internal fun PanelDialog(
    title: String,
    dismiss: () -> Unit,
    sensitive: Boolean = false,
    content: @Composable ColumnScope.() -> Unit,
) {
    Dialog(onDismissRequest = dismiss, properties = dialogProperties(sensitive)) {
        Column(
            Modifier.widthIn(max = 420.dp).fillMaxWidth().card()
                .padding(start = 20.dp, end = 20.dp, top = 10.dp, bottom = 18.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Label(title, Modifier.weight(1f), size = 18)
                Box(Modifier.offset(x = 10.dp)) { Tool(Glyph.CLOSE, LocalLanguage.current.close, onClick = dismiss) }
            }
            content()
        }
    }
}

@Composable
internal fun InputDialog(login: Boolean, dismiss: () -> Unit) {
    val field = remember { TextFieldState() }
    val lang = LocalLanguage.current
    val title = if (login) lang.yandexMusic else lang.newPlaylist
    val hint = if (login) lang.token else lang.playlistName
    val submit = {
        if (field.text.isNotBlank()) {
            Bridge.send(if (login) "login" else "create", field.text.toString().trim())
            field.clearText()
            dismiss()
        }
    }
    PanelDialog(title, dismiss, sensitive = login) {
        Column(
            Modifier.verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (login) {
                Text(lang.subscription, color = muted, fontSize = 12.sp)
            }
            EntryField(field, hint, secret = login, submit = submit)
            Action(if (login) lang.signIn else lang.create, field.text.isNotBlank(), submit)
        }
    }
}

@Composable
internal fun Confirm(title: String, description: String, action: String, dismiss: () -> Unit, accept: () -> Unit) {
    PanelDialog(title, dismiss) {
        Text(description, color = colors.onSurface, maxLines = 4)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(18.dp)) {
            Action(action) {
                accept()
                dismiss()
            }
            Label(LocalLanguage.current.cancel, Modifier.clickable(role = Role.Button, onClick = dismiss).padding(vertical = 14.dp))
        }
    }
}
