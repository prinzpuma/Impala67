package org.impala67.app.study

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.R
import org.impala67.app.ui.components.PanelCard
import org.impala67.app.ui.components.TintButton
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.CardsPhase
import uniffi.impala_ffi.CardsToday
import uniffi.impala_ffi.DeckEntry

/** Teil eines Balkens samt Legende: Bezeichnung, Anzahl, Farbe. */
data class Part(val label: String, val count: Int, val color: Color)

/** Kenntnisstand eines Stapels (`stockParts` in anki-overview.js). */
@Composable
fun stockParts(d: DeckEntry): List<Part> {
    val c = Impala.colors
    return listOf(
        Part("sicher", d.stockMature.toInt(), c.success),
        Part("im Aufbau", d.stockYoung.toInt(), c.accent),
        Part("in Lernschritten", d.stockLearning.toInt(), c.warn),
        Part("neu", d.stockNew.toInt(), c.accent.copy(alpha = 0.35f)),
    )
}

@Composable
private fun dayParts(t: CardsToday): List<Part> {
    val c = Impala.colors
    return listOf(
        Part("gelernt", t.learned.toInt(), c.success),
        Part("wiederholen", t.review.toInt(), c.accent),
        Part(if (t.learn == 1uL) "Lernschritt" else "Lernschritte", t.learn.toInt(), c.warn),
        Part("neu", t.new.toInt(), c.accent.copy(alpha = 0.35f)),
    )
}

/** Gestapelter Balken (`.anki-stack`). */
@Composable
fun StackBar(parts: List<Part>, height: Dp, modifier: Modifier = Modifier) {
    Row(
        modifier.height(height).clip(CircleShape).background(Impala.colors.surfaceHover),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        parts.filter { it.count > 0 }.forEach { Box(Modifier.weight(it.count.toFloat()).fillMaxHeight().background(it.color)) }
    }
}

/** „1 Karte“ / „5 Karten“. */
fun cardsText(n: Int) = if (n == 1) "1 Karte" else "$n Karten"

/** Nächster Termin: „morgen“, „in 3 Tagen“ (`null`: nichts geplant). */
fun nextDayText(days: UInt?): String? = days?.let { if (it == 1u) "morgen" else "in $it Tagen" }

/** Überschrift und Hinweis des Tages (`todayText` in anki-overview.js). */
private fun todayText(t: CardsToday, hasDecks: Boolean): Pair<String, String?> = when (t.phase) {
    CardsPhase.EMPTY ->
        if (hasDecks) "Noch keine Karten" to "Leg die erste an oder importiere einen Stapel."
        else "Leg deinen ersten Stapel an" to "Oder importiere einen aus Anki, TXT oder CSV."
    CardsPhase.OPEN ->
        "${cardsText(t.open.toInt())} ${if (t.open == 1uL) "wartet" else "warten"} auf dich" to
            "etwa ${t.minutes} ${if (t.minutes == 1uL) "Minute" else "Minuten"}"
    CardsPhase.WAITING -> {
        val at = t.nextLearnAt?.let(::formatTime)?.takeIf { it.isNotEmpty() }
        "Kurze Pause" to "${t.learn} ${if (t.learn == 1uL) "Lernschritt" else "Lernschritte"} heute noch" + (at?.let { ", weiter um $it Uhr" } ?: "")
    }
    CardsPhase.DONE -> "Für heute ist alles gelernt" to nextDayText(t.nextInDays)?.let { "Weiter geht es $it." }
}

// funktion: lernen.karten-uebersicht
/** Der heutige Tag (`todayHtml` in anki-overview.js): ein Satz, Lernarten und der Tag als Balken. */
@Composable
fun TodayCard(
    t: CardsToday,
    hasDecks: Boolean,
    onStudy: () -> Unit,
    onMixed: (() -> Unit)?,
    onFeynman: (() -> Unit)?,
    onNewDeck: () -> Unit,
    onImport: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = Impala.colors
    val (title, note) = todayText(t, hasDecks)
    PanelCard(
        modifier.fillMaxWidth(),
        color = if (t.phase == CardsPhase.DONE) c.successPanel else c.panel,
        padding = PaddingValues(Space.s5),
    ) {
        Text(title, style = MaterialTheme.typography.headlineSmall.copy(fontSize = 24.sp, fontWeight = FontWeight.SemiBold), color = c.text)
        if (note != null) Text(note, Modifier.padding(top = Space.s1), fontSize = TextSize.md, color = c.text2)
        if (t.phase == CardsPhase.OPEN || t.phase == CardsPhase.EMPTY) {
            FlowRow(
                Modifier.padding(top = Space.s4),
                horizontalArrangement = Arrangement.spacedBy(Space.s2), verticalArrangement = Arrangement.spacedBy(Space.s1),
            ) {
                if (t.phase == CardsPhase.OPEN) {
                    MainButton("Lernen", R.drawable.ic_i_play, onStudy)
                    onMixed?.let { SideButton("Gemischt", R.drawable.ic_i_shuffle, it) }
                    onFeynman?.let { SideButton("Feynman", R.drawable.ic_i_explain, it) }
                } else {
                    MainButton("Neuer Stapel", R.drawable.ic_i_plus, onNewDeck)
                    SideButton("Import", R.drawable.ic_i_download, onImport)
                }
            }
        }
        if (t.open + t.learned > 0uL) {
            val parts = dayParts(t)
            StackBar(parts, 10.dp, Modifier.fillMaxWidth().padding(top = Space.s4))
            Legend(parts.filter { it.count > 0 }, counts = true, Modifier.padding(top = Space.s3))
        }
    }
}

@Composable
private fun MainButton(text: String, icon: Int, onClick: () -> Unit) {
    val c = Impala.colors
    Button(onClick, Modifier.height(44.dp), colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.onAccent)) {
        Icon(painterResource(icon), null, Modifier.size(16.dp))
        Text(text, Modifier.padding(start = Space.s2), fontSize = TextSize.base, fontWeight = FontWeight.SemiBold)
    }
}

@Composable
private fun SideButton(text: String, icon: Int, onClick: () -> Unit) = TintButton(onClick) {
    Icon(painterResource(icon), null, Modifier.size(16.dp))
    Text(text, Modifier.padding(start = Space.s2), fontSize = TextSize.base, fontWeight = FontWeight.SemiBold)
}

/** Legende zu [StackBar] (`.anki-legend`). */
@Composable
fun Legend(parts: List<Part>, counts: Boolean, modifier: Modifier = Modifier) {
    val c = Impala.colors
    FlowRow(modifier, horizontalArrangement = Arrangement.spacedBy(Space.s4), verticalArrangement = Arrangement.spacedBy(Space.s1)) {
        parts.forEach { p ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s1_5)) {
                Box(Modifier.size(8.dp).clip(CircleShape).background(p.color))
                if (counts) Text("${p.count}", fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold, color = c.text)
                Text(p.label, fontSize = if (counts) TextSize.sm else TextSize.xs, color = c.text2)
            }
        }
    }
}
