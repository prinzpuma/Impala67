package org.impala67.app.study

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.LocalAppearance
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.DeckEntry

/** Was das ⋯-Menü eines Stapels auslösen kann (`deckMenuHtml` in anki-overview.js): nur Verwalten. */
data class DeckMenuActions(
    /** „Karten ansehen“ (nur Seitenleiste; auf der Seite öffnet der Name die Karten). */
    val browse: () -> Unit,
    val newCard: () -> Unit,
    val subdeck: () -> Unit,
    val rename: () -> Unit,
    val options: () -> Unit,
    val stats: () -> Unit,
    val archive: () -> Unit,
    val trash: () -> Unit,
)

/** Unterzeile eines Hauptstapels (`deckNote`). */
private fun deckNote(e: DeckEntry): String = when {
    e.total == 0uL -> "Noch leer"
    e.today > 0uL -> if (e.open) minutesText(e.minutes) else "später heute weiter"
    e.open -> cardsText(e.total.toInt())
    else -> nextDayText(e.nextInDays)?.let { "weiter $it" } ?: "fertig"
}

/**
 * Stapel-Zeile (`deckRow` in anki-overview.js): Name, Unterzeile, Zahl heute, Startknopf mit Ring, ⋯-Menü.
 * Antippen öffnet die Karten des Stapels, der Ring startet das Lernen.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun DeckRow(e: DeckEntry, onOpen: () -> Unit, onStudy: () -> Unit, onToggle: () -> Unit, menu: DeckMenuActions) {
    val c = Impala.colors
    val sub = e.depth > 0
    val compact = LocalAppearance.current.compact
    val turn by animateFloatAsState(if (e.collapsed) 0f else 90f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "chevron")
    Row(
        Modifier.fillMaxWidth().clickable(onClickLabel = "Karten ansehen", onClick = onOpen)
            .defaultMinSize(minHeight = if (sub) 48.dp else if (compact) 52.dp else 62.dp)
            .padding(start = Space.s1 + (e.depth * 20).dp, end = Space.s1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (e.hasKids) {
            IconButton(onToggle, Modifier.size(48.dp)) {
                Icon(
                    painterResource(R.drawable.ic_i_chevron_right), if (e.collapsed) "Unterstapel anzeigen" else "Unterstapel ausblenden",
                    Modifier.size(16.dp).graphicsLayer { rotationZ = turn }, tint = c.text2,
                )
            }
        } else {
            Box(Modifier.width(if (sub) 48.dp else Space.s3))
        }
        Column(Modifier.weight(1f).padding(end = Space.s2)) {
            Text(
                e.label, fontSize = if (sub) TextSize.md else 17.sp, fontWeight = if (sub) FontWeight.Normal else FontWeight.SemiBold,
                color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            if (!sub) Text(deckNote(e), fontSize = TextSize.sm, color = c.text2, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Text(
            if (e.today > 0uL) "${e.today}" else "", Modifier.widthIn(min = 28.dp).padding(end = Space.s1), textAlign = TextAlign.End,
            fontSize = if (sub) TextSize.md else 19.sp, fontWeight = if (sub) FontWeight.Normal else FontWeight.SemiBold, color = c.text,
        )
        Ring(e, onStudy)
        DeckMenu(e.name, menu, withBrowse = false)
    }
}

/** Startknopf; der Ring füllt sich mit dem, was heute schon gelernt ist (`ringHtml`). */
@Composable
private fun Ring(e: DeckEntry, onStudy: () -> Unit) {
    val c = Impala.colors
    if (e.total == 0uL) {
        Box(Modifier.size(48.dp))
        return
    }
    if (!e.open) {
        Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
            Icon(
                painterResource(if (e.today > 0uL) R.drawable.ic_i_clock else R.drawable.ic_i_check),
                if (e.today > 0uL) "Später heute weiter" else "Für heute fertig", Modifier.size(16.dp), tint = c.accent,
            )
        }
        return
    }
    val done = e.learnedToday.toFloat()
    val part = done / (done + e.today.toFloat()).coerceAtLeast(1f)
    val track = c.text.copy(alpha = 0.09f)
    Box(Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onStudy), contentAlignment = Alignment.Center) {
        Canvas(Modifier.size(34.dp)) {
            val stroke = Stroke(2.5.dp.toPx(), cap = StrokeCap.Round)
            drawCircle(track, style = stroke)
            if (part > 0f) drawArc(c.accent, -90f, part * 360f, useCenter = false, style = stroke)
        }
        Icon(painterResource(R.drawable.ic_i_play), "${e.label} lernen", Modifier.size(14.dp), tint = c.accent)
    }
}

/** Stapel-⋯-Menü; „Standard“ lässt sich weder umbenennen noch löschen. */
@Composable
fun DeckMenu(name: String, a: DeckMenuActions, withBrowse: Boolean) {
    var open by remember { mutableStateOf(false) }
    val standard = name == DEFAULT_DECK
    Box {
        IconButton({ open = true }, Modifier.size(48.dp)) {
            Icon(painterResource(R.drawable.ic_i_dots), "Stapel verwalten", Modifier.size(18.dp), tint = Impala.colors.text2)
        }
        DropdownMenu(open, { open = false }, shape = MaterialTheme.shapes.large) {
            @Composable
            fun item(text: String, icon: Int, danger: Boolean = false, action: () -> Unit) = DropdownMenuItem(
                text = { Text(text, color = if (danger) Impala.colors.danger else Impala.colors.text) },
                leadingIcon = { Icon(painterResource(icon), null, Modifier.size(18.dp), tint = if (danger) Impala.colors.danger else Impala.colors.text2) },
                onClick = { open = false; action() },
            )
            if (withBrowse) item("Karten ansehen", R.drawable.ic_i_search, action = a.browse)
            item("Neue Karte", R.drawable.ic_i_plus, action = a.newCard)
            item("Neuer Unterstapel", R.drawable.ic_i_layers, action = a.subdeck)
            if (!standard) item("Umbenennen", R.drawable.ic_i_pen, action = a.rename)
            item("Lernoptionen", R.drawable.ic_i_sliders, action = a.options)
            item("Statistik", R.drawable.ic_i_chart, action = a.stats)
            item("Archivieren", R.drawable.ic_i_archive, action = a.archive)
            if (!standard) item("In den Papierkorb", R.drawable.ic_i_trash, danger = true, action = a.trash)
        }
    }
}
