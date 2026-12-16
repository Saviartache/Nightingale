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
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.SecureFlagPolicy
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
internal fun PickerButton(text: String, onClick: () -> Unit) {
    Row(
        Modifier.widthIn(max = 164.dp).heightIn(min = 48.dp).clip(Control)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(vertical = 4.dp).card().padding(horizontal = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Label(text, Modifier.weight(1f, fill = false), 12)
        Mark(Glyph.DOWN, 18)
    }
}

@Composable
internal fun PanelDialog(
    title: String,
    dismiss: () -> Unit,
    sensitive: Boolean = false,
    content: @Composable ColumnScope.() -> Unit,
) {
    val policy = if (sensitive) SecureFlagPolicy.SecureOn else SecureFlagPolicy.Inherit
    Dialog(onDismissRequest = dismiss, properties = DialogProperties(securePolicy = policy)) {
        Column(
            Modifier.fillMaxWidth().card().padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Label(title, Modifier.weight(1f), size = 17)
                Tool(Glyph.CLOSE, "Закрыть", onClick = dismiss)
            }
            content()
        }
    }
}

@Composable
internal fun InputDialog(login: Boolean, dismiss: () -> Unit) {
    val field = remember { TextFieldState() }
    val title = if (login) "Яндекс Музыка" else "Новый плейлист"
    val hint = if (login) "OAuth-токен" else "Название"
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
                Text("Для прослушивания нужна подписка Плюс. Вход действует до завершения процесса.",
                    color = muted, fontSize = 12.sp)
            }
            EntryField(field, hint, secret = login, submit = submit)
            Action(if (login) "Войти" else "Создать", field.text.isNotBlank(), submit)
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
            Label("Отмена", Modifier.clickable(role = Role.Button, onClick = dismiss).padding(vertical = 14.dp))
        }
    }
}
