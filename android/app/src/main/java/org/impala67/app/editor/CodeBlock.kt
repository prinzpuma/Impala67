package org.impala67.app.editor

import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import uniffi.impala_ffi.MdBlock
import uniffi.impala_ffi.MdBlockKind

/**
 * Codeblock mit Sprache, Kopier-Knopf und farbigem Code. Diagramme zeigen die Grafik; beim Bearbeiten
 * Code mit Live-Vorschau darunter (350 ms wie die PWA).
 */
// funktion: editor.code-hervorhebung
@Composable
internal fun CodeBlock(block: MdBlock, k: MdBlockKind.Code, ctx: ReadContext, editing: Boolean) {
    // Hier oben gemerkt: Der Dialog nimmt dem Eingabefeld den Fokus, der Block wechselt dabei in die Anzeige.
    var askLanguage by rememberSaveable { mutableStateOf(false) }
    val onLanguage = ctx.onCodeLanguage
    if (askLanguage && onLanguage != null) {
        LanguageDialog(k.language) { language ->
            askLanguage = false
            if (language != null) onLanguage(block.id, language)
        }
    }
    val diagram = diagramKind(k.language)
    if (diagram != null && !editing) {
        RichBlock(diagram, k.text, Modifier.padding(vertical = 4.dp))
        return
    }
    val c = Impala.colors
    val shape = RoundedCornerShape(Radius.sm)
    Column(
        Modifier.fillMaxWidth().padding(vertical = 4.dp).clip(shape).background(c.surfaceSubtle).border(1.dp, c.edgeSoft, shape)
            .padding(horizontal = 16.dp, vertical = 10.dp),
    ) {
        Row(Modifier.fillMaxWidth().padding(bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) {
                val label = Modifier.clip(RoundedCornerShape(Radius.xs))
                Text(
                    k.language.ifEmpty { "text" },
                    if (onLanguage == null) label else label.clickable(onClickLabel = "Sprache ändern") { askLanguage = true }.padding(vertical = 3.dp),
                    color = c.text2, fontSize = 12.sp,
                )
            }
            if (!editing) CopyCodeButton(k.text)
        }
        if (editing) {
            ctx.editSlot?.invoke(block, textStyleFor(block, c), Modifier.fillMaxWidth())
            if (diagram != null) RichBlock(diagram, k.text, Modifier.padding(top = 8.dp), debounceMs = 350)
        } else {
            val code = remember(k.language, k.text, c.isDark) { highlightCode(k.language, k.text.ifEmpty { " " }, c.isDark) }
            Text(code, Modifier.horizontalScroll(rememberScrollState()), style = textStyleFor(block, c, ctx.base), softWrap = false)
        }
    }
}

/** Kopier-Knopf am Codeblock (app.js:374–385): Haken für einen Moment, Toast „Code kopiert.“ */
@Composable
private fun CopyCodeButton(text: String) {
    val clipboard = LocalClipboardManager.current
    val context = LocalContext.current
    var copied by remember { mutableStateOf(false) }
    LaunchedEffect(copied) { if (copied) { delay(1500); copied = false } }
    Icon(
        painterResource(if (copied) R.drawable.ic_i_check else R.drawable.ic_i_copy),
        "Code kopieren",
        Modifier.size(22.dp).clip(RoundedCornerShape(Radius.xs)).clickable {
            clipboard.setText(AnnotatedString(text))
            copied = true
            Toast.makeText(context, "Code kopiert.", Toast.LENGTH_SHORT).show()
        }.padding(4.dp),
        tint = Impala.colors.text2,
    )
}

/** Sprache eines Codeblocks abfragen (editor.js `prompt("Sprache:")`); leer = `text`, `null` = abgebrochen. */
@Composable
private fun LanguageDialog(current: String, onDone: (String?) -> Unit) {
    var language by rememberSaveable { mutableStateOf(current.ifEmpty { "javascript" }) }
    AlertDialog(
        onDismissRequest = { onDone(null) },
        title = { Text("Sprache") },
        text = { OutlinedTextField(language, { language = it }, Modifier.fillMaxWidth(), singleLine = true) },
        confirmButton = { TextButton({ onDone(language.trim().ifEmpty { "text" }) }) { Text("Übernehmen") } },
        dismissButton = { TextButton({ onDone(null) }) { Text("Abbrechen") } },
    )
}
