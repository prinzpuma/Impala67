package org.impala67.app.study

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.FlowRow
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
import uniffi.impala_ffi.PracticeKind

/** Kopf des Lernmodus (`.study-top`): zurück, Lernart, „noch N“, Rückgängig, Bearbeiten und Menü. */
@Composable
fun ReviewHeader(
    deck: String?,
    mode: String?,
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
                (deck?.let { deckLabel(it) } ?: "Alle Stapel") + (mode?.let { " · $it" } ?: ""),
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

/** Ende (`restHtml` in anki-study.js): Runde geschafft, kurze Pause oder für heute fertig samt „Noch 10“. */
@Composable
fun ReviewDone(s: ReviewState, onRecheck: () -> Unit, onMore: () -> Unit, onRound: (PracticeKind) -> Unit, onExit: () -> Unit) {
    val c = Impala.colors
    val q = s.queue
    val round = s.practice != null
    val waiting = !round && q.finishedForNow && !q.done
    val title = if (round) "Runde geschafft" else if (waiting) "Kurze Pause" else "Für heute fertig"
    val text = when {
        round -> "Du hast alle Karten dieser Runde gesehen."
        waiting -> {
            val at = q.nextLearnAt?.let(::formatTime)?.takeIf { it.isNotEmpty() }
            (if (q.learn == 1uL) "1 Karte kommt" else "${q.learn} Karten kommen") + " heute noch einmal" + (at?.let { ", die nächste um $it Uhr." } ?: ".")
        }
        else -> (if (s.learned > 0) "${cardsText(s.learned)} gelernt. " else "") +
            (nextDayText(s.nextInDays)?.let { "Die nächsten kommen $it." } ?: "Gerade ist nichts weiter geplant.")
    }
    Column(
        Modifier.fillMaxWidth().padding(Space.s6), horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(Space.s3, Alignment.CenterVertically),
    ) {
        Icon(painterResource(if (waiting) R.drawable.ic_i_clock else R.drawable.ic_i_check), null, Modifier.size(40.dp), tint = c.accent)
        Text(title, style = MaterialTheme.typography.headlineMedium)
        Text(text, fontSize = TextSize.base, color = c.text2, textAlign = TextAlign.Center)
        FlowRow(
            Modifier.padding(top = Space.s2), horizontalArrangement = Arrangement.spacedBy(Space.s2, Alignment.CenterHorizontally),
            verticalArrangement = Arrangement.spacedBy(Space.s2),
        ) {
            @Composable
            fun quiet(label: String, action: () -> Unit) = TintButton(action, strong = false, height = 48.dp) { TintLabel(label, strong = false) }
            if (waiting) {
                TintButton(onRecheck, height = 48.dp) { TintLabel("Weiter, wenn fällig") }
                quiet("Zu den Stapeln", onExit)
            } else {
                val more = if (round) 0 else q.heldBack.toInt()
                if (more > 0) quiet(moreText(more), onMore)
                TintButton(onExit, height = 48.dp) { TintLabel("Zu den Stapeln") }
                if (round || s.learned > 0) quiet("Heute Gelerntes wiederholen") { onRound(PracticeKind.LEARNED_TODAY) }
                if (!round && more == 0) quiet("Alle Karten üben") { onRound(PracticeKind.ALL) }
            }
        }
    }
}
