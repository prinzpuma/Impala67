package org.impala67.app.study

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.ui.components.TintButton
import org.impala67.app.ui.components.TintLabel
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.StudyQueue

/** Kopf des Lernmodus (`.study-top`): zurück, Lernart, „noch N“, Rückgängig, Bearbeiten und Menü. */
@Composable
fun ReviewHeader(
    deck: String?,
    feynman: Boolean,
    leech: Boolean,
    left: Int?,
    canUndo: Boolean,
    onExit: () -> Unit,
    onUndo: () -> Unit,
    onEdit: (() -> Unit)?,
    onSuspend: (() -> Unit)?,
    onOptions: () -> Unit,
) {
    val c = Impala.colors
    var menu by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().padding(horizontal = Space.s1, vertical = Space.s1), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier.weight(1f).defaultMinSize(minHeight = 48.dp).clickable(onClickLabel = "Lernen beenden", onClick = onExit).padding(start = Space.s2),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(painterResource(R.drawable.ic_i_chevron_left), "Lernen beenden", Modifier.size(18.dp), tint = c.text2)
            Text(
                (deck?.let { deckLabel(it) } ?: "Alle Stapel") + if (feynman) " · Mit eigenen Worten" else "",
                Modifier.padding(start = Space.s1), fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        if (leech) Text("oft vergessen", Modifier.padding(end = Space.s3), fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold, color = c.danger, maxLines = 1)
        if (left != null) Text("noch $left", Modifier.padding(end = Space.s1), fontSize = TextSize.sm, color = c.text2, maxLines = 1)
        IconButton(onUndo, Modifier.size(48.dp), enabled = canUndo) {
            Icon(painterResource(R.drawable.ic_i_undo), "Letzte Bewertung rückgängig machen", Modifier.size(18.dp), tint = if (canUndo) c.text2 else c.text2.copy(alpha = 0.35f))
        }
        if (onEdit != null) IconButton(onEdit, Modifier.size(48.dp)) {
            Icon(painterResource(R.drawable.ic_i_pen), "Karte bearbeiten", Modifier.size(18.dp), tint = c.text2)
        }
        Box {
            IconButton({ menu = true }, Modifier.size(48.dp)) {
                Icon(painterResource(R.drawable.ic_i_dots), "Mehr", Modifier.size(18.dp), tint = c.text2)
            }
            DropdownMenu(menu, { menu = false }, shape = MaterialTheme.shapes.large) {
                @Composable
                fun item(text: String, icon: Int, action: () -> Unit) = DropdownMenuItem(
                    text = { Text(text) },
                    leadingIcon = { Icon(painterResource(icon), null, Modifier.size(18.dp), tint = c.text2) },
                    onClick = { menu = false; action() },
                )
                onSuspend?.let { item("Karte aussetzen", R.drawable.ic_i_pause, it) }
                item("Lernoptionen", R.drawable.ic_i_sliders, onOptions)
            }
        }
    }
}

/** „Antwort zeigen“: volle Breite in der Akzentfarbe. */
@Composable
fun RevealButton(onClick: () -> Unit) {
    val c = Impala.colors
    Button(
        onClick, Modifier.fillMaxWidth().defaultMinSize(minHeight = 58.dp), shape = RoundedCornerShape(Radius.lg),
        colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.onAccent),
    ) { Text("Antwort zeigen", fontSize = TextSize.md, fontWeight = FontWeight.SemiBold) }
}

/** Die vier Bewertungen: neutral, nur „Gut“ trägt die Akzentfarbe; darunter der nächste Abstand. */
@Composable
fun GradeButtons(preview: List<String>, onGrade: (Int) -> Unit) {
    val c = Impala.colors
    val labels = listOf("Nochmal", "Schwer", "Gut", "Einfach")
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Space.s2)) {
        labels.forEachIndexed { i, label ->
            val good = i == 2
            Button(
                { onGrade(i + 1) }, Modifier.weight(1f).defaultMinSize(minHeight = 58.dp), shape = RoundedCornerShape(Radius.lg),
                colors = ButtonDefaults.buttonColors(
                    containerColor = if (good) c.accent else c.text.copy(alpha = 0.09f).compositeOver(c.panel),
                    contentColor = if (good) c.onAccent else c.text,
                ),
                contentPadding = PaddingValues(horizontal = 4.dp, vertical = 6.dp),
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(label, fontSize = TextSize.base, fontWeight = FontWeight.SemiBold, maxLines = 1)
                    Text(preview.getOrElse(i) { "" }, fontSize = TextSize.xs, color = if (good) c.onAccent.copy(alpha = 0.85f) else c.text2, maxLines = 1)
                }
            }
        }
    }
}

/** Ende der Sitzung: „Gratulation!“, „Geschafft!“ (später heute noch Lernschritte) oder nichts fällig. */
@Composable
fun ReviewDone(queue: StudyQueue, onRecheck: () -> Unit, onExit: () -> Unit) {
    val c = Impala.colors
    val (title, lines) = when {
        queue.done -> "Für heute fertig" to listOf("Du hast diesen Stapel für heute fertig — keine fälligen Karten und keine offenen Lernschritte mehr.")
        queue.finishedForNow -> "Kurze Pause" to listOfNotNull(
            "Du hast diesen Stapel für den Moment fertig gelernt.",
            queue.nextLearnAt?.let { formatTime(it) }?.takeIf { it.isNotEmpty() }?.let { "Die nächste Lernkarte ist ab $it Uhr wieder dran." }
                ?: "Lernkarten sind später heute wieder dran.",
        )
        else -> "Keine Karten fällig" to listOf("Für diesen Stapel gibt es gerade keine weiteren fälligen Karten zum Lernen.")
    }
    Column(
        Modifier.fillMaxWidth().padding(Space.s6), horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(Space.s3, Alignment.CenterVertically),
    ) {
        Icon(painterResource(R.drawable.ic_i_party), null, Modifier.size(40.dp), tint = if (queue.done) c.success else c.accent)
        Text(title, style = androidx.compose.material3.MaterialTheme.typography.headlineMedium)
        lines.forEach { Text(it, fontSize = TextSize.base, color = c.text2, textAlign = TextAlign.Center) }
        Row(horizontalArrangement = Arrangement.spacedBy(Space.s2), modifier = Modifier.padding(top = Space.s2)) {
            if (queue.finishedForNow && !queue.done) TintButton(onRecheck) { TintLabel("Weiter, wenn fällig") }
            TintButton(onExit, strong = !(queue.finishedForNow && !queue.done)) { TintLabel("Zu den Stapeln", strong = false) }
        }
    }
}
