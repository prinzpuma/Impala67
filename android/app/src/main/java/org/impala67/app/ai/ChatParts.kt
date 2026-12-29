package org.impala67.app.ai

import android.graphics.BitmapFactory
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.editor.MarkdownView
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import org.json.JSONObject
import uniffi.impala_ffi.AiChanges
import uniffi.impala_ffi.aiChanges
import uniffi.impala_ffi.ChatMessage
import uniffi.impala_ffi.refineOptions
import uniffi.impala_ffi.toolLabel

/** Eine Nachricht des Chats je nach Art (`role`); Gedanken und Werkzeuge zeigt [FlowBlock]. [onEdit]: Text zurück ins Eingabefeld. */
@Composable
fun ChatMessageItem(m: ChatMessage, ai: AiChatViewModel, refining: String?, running: Boolean, onEdit: (String) -> Unit) {
    when (m.role) {
        "user" -> UserBubble(m, enabled = !running) { m.mid?.let(ai::editFrom)?.let(onEdit) }
        "assistant" -> if (m.mid == null || m.mid != refining) AssistantMessage(m, ai, running)
        "edit" -> EditCard(
            summary = m.summary ?: "KI-Änderungen",
            undone = m.undone == true,
            extraJson = m.extraJson,
            mid = m.mid,
            canUndo = !running && m.mid != null,
        ) { m.mid?.let(ai::undo) }
        "question" -> QuestionCard(m) { option -> m.mid?.let { ai.answer(it, option) } }
    }
}

/** Nutzernachricht mit Bild- oder Datei-Anhang und dem Stift „Bearbeiten“. */
@Composable
fun UserBubble(m: ChatMessage, enabled: Boolean, onEdit: () -> Unit) {
    val c = Impala.colors
    val extra = remember(m.extraJson) { runCatching { JSONObject(m.extraJson) }.getOrDefault(JSONObject()) }
    val file = extra.optJSONObject("pdfFile") ?: extra.optJSONObject("textFile")
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.Top) {
        if (m.mid != null) {
            Box(
                Modifier.padding(end = Space.s1).size(26.dp).clip(RoundedCornerShape(Radius.sm)).clickable(enabled = enabled, onClick = onEdit),
                contentAlignment = Alignment.Center,
            ) { Icon(painterResource(R.drawable.ic_i_pen), "Nachricht bearbeiten", Modifier.size(12.dp), tint = c.text2.copy(alpha = 0.6f)) }
        }
        Column(
            Modifier.clip(RoundedCornerShape(Radius.lg)).background(c.bubble).padding(horizontal = Space.s3, vertical = Space.s2),
            verticalArrangement = Arrangement.spacedBy(Space.s1),
        ) {
            m.image?.let { url -> DataUrlImage(url, Modifier.heightIn(max = IMAGE_HEIGHT).clip(RoundedCornerShape(Radius.sm))) }
            file?.let { f ->
                val pdf = extra.has("pdfFile")
                Text((if (pdf) "PDF · " else "Datei · ") + f.optString("name"), color = c.text2, fontSize = TextSize.xs, fontWeight = FontWeight.Medium)
            }
            if (!m.content.isNullOrEmpty()) Text(m.content.orEmpty(), color = c.text, fontSize = TextSize.base)
        }
    }
}

/** Antwort als Markdown, darunter als Symbole „Kopieren“ und „Anpassen“ (Stufen aus dem Kern). */
@Composable
fun AssistantMessage(m: ChatMessage, ai: AiChatViewModel, running: Boolean) {
    val clipboard = LocalClipboardManager.current
    var menu by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth()) {
        MarkdownView(m.content.orEmpty(), Modifier.fillMaxWidth())
        Row {
            SmallAction(R.drawable.ic_i_copy, "Kopieren") {
                clipboard.setText(AnnotatedString(m.content.orEmpty()))
                ai.notice("Antwort kopiert.")
            }
            Box {
                SmallAction(R.drawable.ic_i_sparkles, "Anpassen", enabled = !running) { menu = true }
                DropdownMenu(menu, { menu = false }) {
                    REFINE_OPTIONS.forEach { r ->
                        DropdownMenuItem(text = { Text(r.label) }, onClick = { menu = false; m.mid?.let { ai.refine(it, r) } })
                    }
                }
            }
        }
    }
}

/** Stufen von „Anpassen“ (`impala_ai::ablauf`). */
private val REFINE_OPTIONS by lazy { refineOptions() }

/** Antwort-Werkzeug: nur Symbol, gedämpft wie `.msg-tool-btn` der PWA. */
@Composable
private fun SmallAction(icon: Int, label: String, enabled: Boolean = true, onClick: () -> Unit) {
    Box(
        Modifier.size(40.dp).clip(RoundedCornerShape(Radius.sm)).clickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { Icon(painterResource(icon), label, Modifier.size(15.dp), tint = Impala.colors.text2.copy(alpha = 0.6f)) }
}

/** Höhe eines Bildes im Verlauf. */
private val IMAGE_HEIGHT = 180.dp

/** Bild aus einer Data-URL (Anhänge). */
@Composable
fun DataUrlImage(url: String, modifier: Modifier = Modifier) {
    val maxHeightPx = with(LocalDensity.current) { IMAGE_HEIGHT.roundToPx() }
    val bmp = remember(url) {
        runCatching {
            val bytes = Base64.decode(url.substringAfter(","), Base64.DEFAULT)
            // Nur so groß wie angezeigt: Ein volles 1600-px-Bild je Nachricht ließ das Blättern im Verlauf stocken.
            val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, o)
            o.inSampleSize = 1
            while (o.outHeight / (o.inSampleSize * 2) >= maxHeightPx) o.inSampleSize *= 2
            o.inJustDecodeBounds = false
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, o)?.asImageBitmap()
        }.getOrNull()
    }
    bmp?.let { Image(it, null, modifier) }
}

// funktion: lernen.chat-ablauf
/** Pille des Ablaufs („Nachgedacht · 3 Schritte“, `.flow-toggle` der PWA). */
@Composable
private fun FlowPill(label: String, expanded: Boolean, onToggle: () -> Unit) {
    val c = Impala.colors
    Row(
        Modifier.clip(CircleShape).background(c.surface).clickable(onClick = onToggle)
            .heightIn(min = 36.dp).padding(horizontal = Space.s3),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.s2),
    ) {
        Icon(painterResource(R.drawable.ic_i_bulb), null, Modifier.size(14.dp), tint = c.text2)
        Text(label, color = c.text2, fontSize = TextSize.sm, fontWeight = FontWeight.Medium)
        Icon(
            painterResource(R.drawable.ic_i_chevron_right), if (expanded) "Einklappen" else "Aufklappen",
            Modifier.size(11.dp).rotate(if (expanded) 90f else 0f), tint = c.text2,
        )
    }
}

/** Gedanken und Werkzeuge zwischen Frage und Antwort als eine Zeile; Antippen zeigt die Einträge. */
@Composable
fun FlowBlock(label: String, steps: List<ChatMessage>) {
    val c = Impala.colors
    var expanded by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        FlowPill(label, expanded) { expanded = !expanded }
        if (expanded) steps.forEach { m ->
            if (m.role == "tool") {
                val tint = if (m.error == true) c.danger else c.text2
                Row(Modifier.padding(start = Space.s3), horizontalArrangement = Arrangement.spacedBy(Space.s2)) {
                    Icon(painterResource(R.drawable.ic_i_gear), null, Modifier.padding(top = 2.dp).size(14.dp), tint = tint)
                    val detail = m.detail?.takeIf { it.isNotBlank() }?.let { " · $it" }.orEmpty()
                    Text(toolLabel(m.name.orEmpty()) + detail, color = tint, fontSize = TextSize.sm)
                }
            } else {
                Text(m.reasoning.orEmpty().trim(), Modifier.padding(start = FLOW_INDENT), color = c.text2, fontSize = TextSize.sm)
            }
        }
    }
}

/** Text der Einträge steht unter der Beschriftung der Pille (Rand + Symbol + Abstand). */
private val FLOW_INDENT = Space.s3 + 14.dp + Space.s2

/** Gedankengang während der Antwort: die letzten zwei Zeilen, ausklappbar (`thinkingLiveHtml`). */
@Composable
private fun ThinkLive(text: String) {
    var expanded by rememberSaveable { mutableStateOf(false) }
    val shown = if (expanded) text else text.trimEnd().lines().takeLast(2).joinToString("\n")
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        FlowPill("Denkt nach…", expanded) { expanded = !expanded }
        Text(shown, Modifier.padding(start = FLOW_INDENT), color = Impala.colors.text2, fontSize = TextSize.sm)
    }
}

// funktion: lernen.aenderungskarte
/** Änderungs-Karte mit „Änderungen anzeigen“ (Seiten-Diff) und „Rückgängig“ (`editCardHtml`). */
@Composable
fun EditCard(
    summary: String,
    undone: Boolean,
    extraJson: String = "{}",
    mid: String? = null,
    canUndo: Boolean = !undone,
    onUndo: () -> Unit,
) {
    val c = Impala.colors
    var showDiff by remember(mid, extraJson.length) { mutableStateOf(false) }
    val changeSet by produceState<AiChanges?>(initialValue = null, mid, extraJson.length) {
        value = if (extraJson.length <= 2) {
            null
        } else {
            withContext(Dispatchers.Default) { aiChanges(extraJson) }
        }
    }
    val statusText = if (undone) "Rückgängig gemacht" else "Atomar gespeichert"
    val undoEnabled = !undone && canUndo

    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.md)).background(c.surface)
            .border(1.dp, c.edge, RoundedCornerShape(Radius.md)).padding(Space.s3),
        verticalArrangement = Arrangement.spacedBy(Space.s1),
    ) {
        Text(summary, color = c.text, fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold)
        if (changeSet != null) {
            Text(statusText, color = c.text2, fontSize = TextSize.xs)
            Row(
                Modifier.fillMaxWidth().padding(top = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Box(
                    Modifier
                        .clip(RoundedCornerShape(Radius.xs))
                        .background(c.surfaceHover)
                        .clickable { showDiff = true }
                        .padding(horizontal = Space.s2, vertical = Space.s1),
                ) {
                    Text(
                        "Änderungen anzeigen",
                        color = c.text,
                        fontSize = TextSize.xs,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                    )
                }
                UndoAction(enabled = undoEnabled, onClick = onUndo)
            }
        } else {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(statusText, Modifier.weight(1f), color = c.text2, fontSize = TextSize.xs)
                UndoAction(enabled = undoEnabled, onClick = onUndo)
            }
        }
    }

    val changes = changeSet
    if (showDiff && changes != null) {
        ChatDiffDialog(
            title = summary,
            changes = changes,
            undone = undone,
            canUndo = undoEnabled,
            onUndo = onUndo,
            onDismiss = { showDiff = false },
        )
    }
}

@Composable
private fun UndoAction(enabled: Boolean, onClick: () -> Unit) {
    val c = Impala.colors
    Box(
        Modifier.clip(RoundedCornerShape(Radius.sm)).clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = Space.s2, vertical = Space.s1),
    ) {
        Text(
            "↺ Rückgängig",
            color = if (enabled) c.accent else c.text2.copy(alpha = 0.4f),
            fontSize = TextSize.xs,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
        )
    }
}

/** Rückfrage (`ask_choice`): Optionen als Knöpfe, nach der Antwort nur noch die gewählte Option. */
@Composable
fun QuestionCard(m: ChatMessage, onAnswer: (String) -> Unit) {
    val c = Impala.colors
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.md)).background(c.surface)
            .border(1.dp, c.edge, RoundedCornerShape(Radius.md)).padding(Space.s3),
        verticalArrangement = Arrangement.spacedBy(Space.s2),
    ) {
        Text("Rückfrage", color = c.text2, fontSize = TextSize.xs, fontWeight = FontWeight.SemiBold)
        Text(m.question.orEmpty(), color = c.text, fontSize = TextSize.base)
        if (m.answered == true) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s1)) {
                Icon(painterResource(R.drawable.ic_i_check), null, Modifier.size(14.dp), tint = c.success)
                Text(m.answer.orEmpty(), color = c.text, fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold)
            }
        } else {
            m.options.orEmpty().forEach { option ->
                Box(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.sm)).border(1.dp, c.edge, RoundedCornerShape(Radius.sm))
                        .clickable { onAnswer(option) }.padding(horizontal = Space.s3, vertical = Space.s2),
                ) {
                    Text(option, color = c.text, fontSize = TextSize.sm)
                }
            }
        }
    }
}

/** Antwort in Arbeit: Gedankengang, Entwurf oder Statuszeile (`busy`-Zeile der PWA). */
@Composable
fun LiveBlock(thinking: String, draft: String, tool: String?) {
    val c = Impala.colors
    Column(verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        if (thinking.isNotEmpty()) ThinkLive(thinking)
        if (draft.isNotEmpty()) {
            MarkdownView(draft, Modifier.fillMaxWidth())
        } else if (thinking.isEmpty() || tool != null) {
            Text(tool?.let { "${toolLabel(it)} …" } ?: "Denkt nach…", color = c.text2, fontSize = TextSize.sm, fontStyle = FontStyle.Italic)
        }
    }
}

/** Fehler des Laufs mit dem Weg zu den KI-Einstellungen. */
@Composable
fun ErrorBox(error: AiError, onOpenSettings: () -> Unit) {
    val c = Impala.colors
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.md)).background(c.alertBg).padding(Space.s3),
        verticalArrangement = Arrangement.spacedBy(Space.s2),
    ) {
        Text("Fehler: " + error.message, color = c.alertText, fontSize = TextSize.sm)
        if (error.withImage) Text(
            "Für Bilder braucht es ein Modell mit Bildverständnis (Vision).",
            color = c.alertText, fontSize = TextSize.xs,
        )
        Box(Modifier.clip(RoundedCornerShape(Radius.sm)).clickable(onClick = onOpenSettings).padding(vertical = Space.s1)) {
            Text("KI-Einstellungen öffnen", color = c.accent, fontSize = TextSize.sm, fontWeight = FontWeight.Medium)
        }
    }
}
