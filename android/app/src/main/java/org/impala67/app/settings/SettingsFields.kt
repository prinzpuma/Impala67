package org.impala67.app.settings

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize

/** Titel, Erläuterung und eine Auswahl als Segmente über die ganze Breite (`UI.segmented` der PWA). */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun <T> SettingsChoiceRow(title: String, description: String?, options: List<Pair<T, String>>, selected: T, onSelect: (T) -> Unit) {
    Column(
        Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s3),
        verticalArrangement = Arrangement.spacedBy(Space.s2),
    ) {
        Text(title, style = MaterialTheme.typography.titleMedium)
        if (description != null) Text(description, style = MaterialTheme.typography.bodySmall, color = Impala.colors.text2)
        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
            options.forEachIndexed { index, (value, label) ->
                SegmentedButton(
                    selected = value == selected,
                    onClick = { onSelect(value) },
                    shape = SegmentedButtonDefaults.itemShape(index = index, count = options.size),
                    label = { Text(label) },
                )
            }
        }
    }
}

/**
 * Einzeiliges Feld, das beim Verlassen (oder Enter) speichert – wie `inpHomeName` und `inpHomeTopics`
 * in der PWA. Ohne Änderung wird nichts geschrieben.
 */
@Composable
fun SettingsTextField(label: String, stored: String, placeholder: String, supporting: String?, onCommit: (String) -> Unit) {
    var text by remember(stored) { mutableStateOf(stored) }
    // Zuletzt gespeicherter Stand: Enter und das Schließen danach sollen nicht zweimal speichern.
    var sent by remember(stored) { mutableStateOf(stored) }
    var wasFocused by remember { mutableStateOf(false) }
    val currentCommit by rememberUpdatedState(onCommit)
    fun commit() {
        if (text.trim() == sent.trim()) return
        sent = text
        currentCommit(text)
    }
    // Einstellungen geschlossen oder Bereich gewechselt, während das Feld noch den Fokus hat: Dann kommt
    // kein Fokuswechsel mehr an, und die Eingabe ging verloren.
    val leave by rememberUpdatedState(::commit)
    DisposableEffect(Unit) { onDispose { leave() } }
    val field: @Composable (Modifier) -> Unit = { m ->
        SettingsInput(
            text, { text = it }, placeholder,
            m.semantics { contentDescription = label }.onFocusChanged { state ->
                if (wasFocused && !state.isFocused) commit()
                wasFocused = state.isFocused
            },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { commit() }),
        )
    }
    // `.settings-input-row`: Text links, Feld rechts; schmal untereinander.
    BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s3)) {
        val head: @Composable (Modifier) -> Unit = { m ->
            Column(m, verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(label, style = MaterialTheme.typography.bodyLarge, color = Impala.colors.text)
                if (supporting != null) Text(supporting, style = MaterialTheme.typography.bodyMedium, color = Impala.colors.text2)
            }
        }
        if (maxWidth < 420.dp) {
            Column(verticalArrangement = Arrangement.spacedBy(Space.s2)) { head(Modifier); field(Modifier.fillMaxWidth()) }
        } else {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s4)) {
                head(Modifier.weight(0.8f)); field(Modifier.weight(1.2f))
            }
        }
    }
}

/** Schlichtes einzeiliges Eingabefeld (`input` der PWA): getönte Fläche, Rand erst im Fokus kräftig. */
@Composable
internal fun SettingsInput(
    value: String,
    onChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    @DrawableRes icon: Int? = null,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    keyboardActions: KeyboardActions = KeyboardActions.Default,
) {
    val c = Impala.colors
    var focused by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(Radius.md)
    BasicTextField(
        value, onChange, modifier.onFocusChanged { focused = it.isFocused },
        singleLine = true,
        textStyle = TextStyle(color = c.text, fontSize = TextSize.base),
        cursorBrush = SolidColor(c.accent),
        keyboardOptions = keyboardOptions,
        keyboardActions = keyboardActions,
        decorationBox = { inner ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 40.dp).clip(shape).background(c.surface).border(1.dp, if (focused) c.accent else c.edgeSoft, shape)
                    .padding(horizontal = Space.s3),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s2),
            ) {
                if (icon != null) Icon(painterResource(icon), null, Modifier.size(15.dp), tint = c.text2)
                Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                    if (value.isEmpty()) Text(placeholder, color = c.text2, fontSize = TextSize.base, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    inner()
                }
            }
        },
    )
}

/** Textfeld einer Einstellung aus dem Katalog. */
@Composable
fun SettingsItemField(id: String, stored: String, placeholder: String, onCommit: (String) -> Unit) {
    val item = SettingsCatalog.item(id)
    SettingsTextField(item.label, stored, placeholder, item.description, onCommit)
}
