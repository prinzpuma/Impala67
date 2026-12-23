package org.impala67.app.study

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.ui.components.TintButton
import org.impala67.app.ui.components.TintLabel
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.DeckEntry

/** Was das ⋯-Menü eines Stapels auslösen kann (`deckMenuHtml` in anki-overview.js). */
data class DeckMenuActions(
    val browse: () -> Unit,
    val subdeck: () -> Unit,
    val rename: () -> Unit,
    val duplicate: () -> Unit,
    val options: () -> Unit,
    val archive: () -> Unit,
    val trash: () -> Unit,
    /** „Feynman“: Stapel im Feynman-Lernmodus lernen (nur mit offenen Karten). */
    val feynman: (() -> Unit)? = null,
)

/**
 * Stapel-Zeile (`deckRowHtml` in anki-overview.js): Name, Kenntnisstand als Balken, heute offene Karten mit
 * Dauer, ⋯-Menü. Antippen lernt den Stapel; ist nichts offen, zeigt es seine Karten.
 */
@Composable
fun DeckRow(e: DeckEntry, compact: Boolean, onStudy: () -> Unit, onToggle: () -> Unit, menu: DeckMenuActions) {
    val c = Impala.colors
    val sub = e.depth > 0
    Row(
        Modifier.fillMaxWidth().clickable(onClickLabel = if (e.open) "Lernen" else "Karten ansehen", onClick = if (e.open) onStudy else menu.browse)
            .defaultMinSize(minHeight = if (sub) 56.dp else 68.dp)
            .padding(start = Space.s2 + (maxOf(0, e.depth - 1) * 20).dp, top = Space.s1, bottom = Space.s1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(36.dp)) { if (e.hasKids) Chevron(e, onToggle) }
        Column(Modifier.weight(1f).padding(end = Space.s3)) {
            Text(
                e.label, fontSize = if (sub) TextSize.base else TextSize.md, fontWeight = if (sub) FontWeight.Medium else FontWeight.SemiBold,
                color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            Text(
                (if (e.total > 0uL) cardsText(e.total.toInt()) else "Noch leer") + if (e.suspended > 0uL) " · ${e.suspended} ausgesetzt" else "",
                fontSize = TextSize.xs, color = c.text2, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            if (compact && e.total > e.suspended) StackBar(stockParts(e), 4.dp, Modifier.fillMaxWidth().padding(top = Space.s1))
        }
        if (!compact && e.total > e.suspended) StackBar(stockParts(e), 6.dp, Modifier.width(140.dp))
        Today(e, Modifier.widthIn(min = 64.dp).padding(start = Space.s2))
        if (!compact && !sub && e.open) TintButton(onStudy, Modifier.padding(start = Space.s3)) { TintLabel("Lernen") }
        DeckMenu(e.name, menu)
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Chevron(e: DeckEntry, onToggle: () -> Unit) {
    val turn by animateFloatAsState(if (e.collapsed) 0f else 90f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "chevron")
    IconButton(onToggle, modifier = Modifier.size(36.dp), shapes = IconButtonDefaults.shapes()) {
        Icon(
            painterResource(R.drawable.ic_i_chevron_right), if (e.collapsed) "Unterstapel anzeigen" else "Unterstapel ausblenden",
            Modifier.size(16.dp).graphicsLayer { rotationZ = turn }, tint = Impala.colors.text2,
        )
    }
}

/** Heute offene Karten mit Dauer; sonst, wann der Stapel wieder dran ist (`deckToday`). */
@Composable
private fun Today(e: DeckEntry, modifier: Modifier) {
    val c = Impala.colors
    Column(modifier, horizontalAlignment = Alignment.End) {
        if (e.today > 0uL) {
            Text("${e.today}", fontSize = if (e.depth > 0) TextSize.md else TextSize.lg, fontWeight = FontWeight.SemiBold, color = c.text)
            Text(if (e.open) "${e.minutes} Min." else "später", fontSize = TextSize.xs, color = c.text2)
        } else if (e.total > 0uL) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s1)) {
                Icon(painterResource(R.drawable.ic_i_check), null, Modifier.size(12.dp), tint = c.success)
                Text(nextDayText(e.nextInDays) ?: "fertig", fontSize = TextSize.xs, color = c.text2)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun DeckMenu(name: String, a: DeckMenuActions) {
    var open by remember { mutableStateOf(false) }
    val standard = name == DEFAULT_DECK
    Box {
        IconButton({ open = true }, modifier = Modifier.size(44.dp), shapes = IconButtonDefaults.shapes()) {
            Icon(painterResource(R.drawable.ic_i_dots), "Weitere Optionen", Modifier.size(18.dp), tint = Impala.colors.text2)
        }
        DropdownMenu(open, { open = false }, shape = MaterialTheme.shapes.large) {
            @Composable
            fun item(text: String, icon: Int, danger: Boolean = false, action: () -> Unit) = DropdownMenuItem(
                text = { Text(text, color = if (danger) Impala.colors.danger else Impala.colors.text) },
                leadingIcon = { Icon(painterResource(icon), null, Modifier.size(18.dp), tint = if (danger) Impala.colors.danger else Impala.colors.text2) },
                onClick = { open = false; action() },
            )
            a.feynman?.let { item("Feynman", R.drawable.ic_i_explain, action = it) }
            item("Karten ansehen", R.drawable.ic_i_search, action = a.browse)
            item("Unterstapel anlegen", R.drawable.ic_i_plus, action = a.subdeck)
            if (!standard) item("Umbenennen", R.drawable.ic_i_pen, action = a.rename)
            item("Duplizieren", R.drawable.ic_i_copy, action = a.duplicate)
            item("Optionen", R.drawable.ic_i_gear, action = a.options)
            item("Archivieren", R.drawable.ic_i_archive, action = a.archive)
            if (!standard) item("In Papierkorb", R.drawable.ic_i_trash, danger = true, action = a.trash)
        }
    }
}
