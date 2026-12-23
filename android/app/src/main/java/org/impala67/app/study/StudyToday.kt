package org.impala67.app.study

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.R
import org.impala67.app.ui.components.TintButton
import org.impala67.app.ui.components.TintLabel
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.LocalAppearance
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.CardsPhase
import uniffi.impala_ffi.CardsToday

/** „1 Karte“ / „5 Karten“. */
fun cardsText(n: Int) = if (n == 1) "1 Karte" else "$n Karten"

/** Nächster Termin: „morgen“, „in 3 Tagen“ (`null`: nichts geplant). */
fun nextDayText(days: UInt?): String? = days?.let { if (it == 1u) "morgen" else "in $it Tagen" }

/** „etwa 1 Minute“ / „etwa 13 Minuten“. */
fun minutesText(n: ULong) = if (n == 1uL) "etwa 1 Minute" else "etwa $n Minuten"

/** Überschrift und Hinweis des Tages (`dayText` in anki-overview.js). */
private fun dayText(t: CardsToday, hasDecks: Boolean): Pair<String, String> = when (t.phase) {
    CardsPhase.EMPTY ->
        if (hasDecks) "Noch keine Karten" to "Schreib die erste Karte oder importiere welche."
        else "Leg deinen ersten Stapel an" to "Oder importiere einen aus Anki, TXT oder CSV."
    CardsPhase.OPEN ->
        "${cardsText(t.open.toInt())} heute" to minutesText(t.minutes) + if (t.learned > 0uL) ", ${t.learned} schon gelernt" else ""
    CardsPhase.WAITING -> {
        val at = t.nextLearnAt?.let(::formatTime)?.takeIf { it.isNotEmpty() }
        "Kurze Pause" to (if (t.open == 1uL) "1 Karte kommt" else "${t.open} Karten kommen") + " heute noch einmal" + (at?.let { ", ab $it Uhr" } ?: "")
    }
    CardsPhase.DONE -> "Für heute fertig" to (nextDayText(t.nextInDays)?.let { "Weiter geht es $it" } ?: "Gerade ist nichts geplant")
}

// funktion: lernen.karten-uebersicht
/** Der heutige Tag (`dayHtml` in anki-overview.js), flach auf der Seite: ein Satz und „Lernen“. */
@Composable
fun DayHeader(
    t: CardsToday,
    hasDecks: Boolean,
    onStudy: () -> Unit,
    onFeynman: (() -> Unit)?,
    onNewDeck: () -> Unit,
    onNewCard: () -> Unit,
    onImport: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = Impala.colors
    val (title, note) = dayText(t, hasDecks)
    FlowRow(
        modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween,
        verticalArrangement = Arrangement.spacedBy(Space.s3), itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.padding(end = Space.s3)) {
            Text(
                title, fontSize = if (LocalAppearance.current.compact) 27.sp else 32.sp, lineHeight = 36.sp,
                fontWeight = FontWeight.Bold, color = c.text,
            )
            Text(note, Modifier.padding(top = Space.s1), fontSize = TextSize.md, color = c.text2)
        }
        when (t.phase) {
            CardsPhase.OPEN -> StudyButton(onStudy, onFeynman)
            CardsPhase.EMPTY -> Row(horizontalArrangement = Arrangement.spacedBy(Space.s2)) {
                TintButton(onImport, strong = false, height = 48.dp) { TintLabel("Importieren", strong = false) }
                TintButton(if (hasDecks) onNewCard else onNewDeck, height = 48.dp) { TintLabel(if (hasDecks) "Neue Karte" else "Neuer Stapel") }
            }
            else -> Unit
        }
    }
}

/** „Lernen“ mit den weiteren Lernarten hinter dem Pfeil (`.kk-go`). */
@Composable
fun StudyButton(onStudy: () -> Unit, onFeynman: (() -> Unit)?) {
    val c = Impala.colors
    var open by remember { mutableStateOf(false) }
    Row(Modifier.clip(androidx.compose.foundation.shape.RoundedCornerShape(Radius.md)).background(c.accent), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.clickable(onClick = onStudy).defaultMinSize(minHeight = 48.dp).padding(start = 22.dp, end = if (onFeynman == null) 22.dp else 10.dp), contentAlignment = Alignment.Center) {
            Text("Lernen", fontSize = TextSize.md, fontWeight = FontWeight.SemiBold, color = c.onAccent)
        }
        if (onFeynman != null) {
            Box {
                Box(Modifier.clip(CircleShape).clickable { open = true }.size(48.dp), contentAlignment = Alignment.Center) {
                    Icon(painterResource(R.drawable.ic_i_chevron_down), "Weitere Lernarten", Modifier.size(16.dp), tint = c.onAccent)
                }
                DropdownMenu(open, { open = false }, shape = MaterialTheme.shapes.large) {
                    DropdownMenuItem(
                        text = {
                            Column {
                                Text("Mit eigenen Worten")
                                Text("Erst erklären, dann prüft die KI", fontSize = TextSize.xs, color = c.text2)
                            }
                        },
                        leadingIcon = { Icon(painterResource(R.drawable.ic_i_explain), null, Modifier.size(18.dp), tint = c.text2) },
                        onClick = { open = false; onFeynman() },
                    )
                }
            }
        }
    }
}
