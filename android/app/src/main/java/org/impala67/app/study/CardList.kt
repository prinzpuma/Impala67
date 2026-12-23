package org.impala67.app.study

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.LocalAppearance
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.CardInfo
import uniffi.impala_ffi.CardStage
import java.time.Instant
import java.time.ZoneId
import java.time.temporal.ChronoUnit

private fun dueAt(card: CardInfo): Instant? = runCatching { Instant.parse(card.due) }.getOrNull()

private fun isDue(card: CardInfo, now: Instant) = dueAt(card)?.let { !it.isAfter(now) } ?: true

/** „Zeigen“ im Filtermenü (`FILTERS` in anki-cards.js). */
enum class CardFilter(val label: String, val test: (BrowserCard, Instant) -> Boolean) {
    ALL("Alle", { _, _ -> true }),
    DUE("Fällig", { b, now -> !b.card.suspended && b.card.stage != CardStage.NEW && isDue(b.card, now) }),
    NEW("Neu", { b, _ -> !b.card.suspended && b.card.stage == CardStage.NEW }),
    HARD("Oft vergessen", { b, _ -> b.lapses >= 3 || b.card.leech }),
    OFF("Ausgesetzt", { b, _ -> b.card.suspended }),
}

/** „Sortieren“ im Filtermenü (`SORTS`). */
enum class CardSort(val label: String, val order: Comparator<BrowserCard>) {
    DUE("Nächster Termin", compareBy { it.card.due }),
    CREATED("Neueste zuerst", compareByDescending { it.card.created }),
    LAPSES("Am häufigsten vergessen", compareByDescending { it.lapses }),
    FRONT("Alphabetisch", compareBy { it.frontText.lowercase() }),
}

/** Wann die Karte wieder kommt (`whenText`). */
private fun whenText(card: CardInfo, now: Instant): String {
    if (card.suspended) return "ausgesetzt"
    if (card.stage == CardStage.NEW) return "neu"
    val due = dueAt(card) ?: return "heute"
    if (!due.isAfter(now)) return "heute"
    val zone = ZoneId.systemDefault()
    val days = ChronoUnit.DAYS.between(now.atZone(zone).toLocalDate(), due.atZone(zone).toLocalDate())
    return if (days <= 0) "später heute" else if (days == 1L) "morgen" else "in $days Tagen"
}

/** Zwischenüberschrift eines Unterstapels; Antippen öffnet ihn. */
@Composable
fun DeckHeading(deck: String, root: String?, onOpen: () -> Unit) {
    val path = if (root == null) deck else deck.removePrefix(root + DECK_SEP)
    Box(Modifier.fillMaxWidth().clickable(onClick = onOpen).defaultMinSize(minHeight = 48.dp).padding(horizontal = Space.s3), contentAlignment = Alignment.CenterStart) {
        Text(path.replace(DECK_SEP, " / "), fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold, color = Impala.colors.text)
    }
}

/** Eine Zeile (`.kk-row`): Frage in einer Zeile, rechts der nächste Termin. */
@Composable
fun CardRow(b: BrowserCard, selected: Boolean, now: Instant, onClick: () -> Unit) {
    val c = Impala.colors
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.md))
            .background(if (selected) c.text.copy(alpha = 0.09f) else Color.Transparent)
            .clickable(onClick = onClick).defaultMinSize(minHeight = if (LocalAppearance.current.compact) 48.dp else 52.dp)
            .padding(horizontal = Space.s3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(b.frontText.ifBlank { "(leer)" }, Modifier.weight(1f), fontSize = TextSize.md, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(whenText(b.card, now), Modifier.padding(start = Space.s3), fontSize = TextSize.sm, color = c.text2, maxLines = 1)
    }
}

/** EIN Menü für Zeigen und Sortieren. */
@Composable
fun FilterMenu(cards: List<BrowserCard>, filter: CardFilter, sort: CardSort, now: Instant, onFilter: (CardFilter) -> Unit, onSort: (CardSort) -> Unit) {
    val c = Impala.colors
    var open by remember { mutableStateOf(false) }
    val on = filter != CardFilter.ALL
    Box {
        Row(
            Modifier.clip(RoundedCornerShape(Radius.md)).background(if (on) c.accent.copy(alpha = 0.16f) else c.text.copy(alpha = 0.05f))
                .clickable(onClickLabel = "Filtern und sortieren") { open = true }.defaultMinSize(minHeight = 48.dp).padding(horizontal = Space.s3),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(painterResource(R.drawable.ic_i_sliders), null, Modifier.size(16.dp), tint = if (on) c.accent else c.text2)
            Text(if (on) filter.label else "Filter", Modifier.padding(start = Space.s1_5), fontSize = TextSize.base, color = if (on) c.accent else c.text, maxLines = 1)
        }
        DropdownMenu(open, { open = false }, shape = MaterialTheme.shapes.large) {
            @Composable
            fun item(text: String, checked: Boolean, hint: String?, action: () -> Unit) = DropdownMenuItem(
                text = { Text(text, fontWeight = if (checked) FontWeight.SemiBold else FontWeight.Normal) },
                leadingIcon = { if (checked) Icon(painterResource(R.drawable.ic_i_check), null, Modifier.size(16.dp), tint = c.accent) else Box(Modifier.size(16.dp)) },
                trailingIcon = hint?.let { { Text(it, fontSize = TextSize.sm, color = c.text2) } },
                onClick = { open = false; action() },
            )
            @Composable
            fun heading(text: String) = Text(text, Modifier.padding(horizontal = Space.s4, vertical = Space.s1), fontSize = TextSize.xs, color = c.text2)
            heading("Zeigen")
            CardFilter.entries.forEach { f -> item(f.label, f == filter, "${cards.count { f.test(it, now) }}") { onFilter(f) } }
            HorizontalDivider(color = c.edgeSoft)
            heading("Sortieren")
            CardSort.entries.forEach { s -> item(s.label, s == sort, null) { onSort(s) } }
        }
    }
}
