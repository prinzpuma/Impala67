package org.impala67.app.study

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import kotlinx.coroutines.launch
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.ui.components.TintButton
import org.impala67.app.ui.components.TintLabel
import org.impala67.app.ui.desk.AiButtonSpace
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import java.text.Collator
import java.time.Instant
import java.util.Locale

private data class Editor(val cardId: String?, val deck: String?)

// funktion: lernen.karten-tabs
/**
 * Karten eines Stapels samt Unterstapeln (`null`: alle), web/anki-cards.js: Suche, ein Filtermenü, nach
 * Unterstapel gruppiert. Breit steht die gewählte Karte rechts daneben, schmal kommt sie als Blatt von unten.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun CardBrowserScreen(
    store: ImpalaStore,
    deck: String?,
    cardId: String?,
    onBack: () -> Unit,
    onOpenDeck: (String) -> Unit,
    onStart: (StudyStart) -> Unit,
    onStats: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val vm = viewModel { CardBrowserViewModel(store, deck) }
    val decks = viewModel { StudyViewModel(store) }
    val all by vm.cards.collectAsStateWithLifecycle()
    val data by decks.data.collectAsStateWithLifecycle()
    val queue by vm.queue.collectAsStateWithLifecycle()
    val error by vm.error.collectAsStateWithLifecycle()
    val deckError by decks.error.collectAsStateWithLifecycle()
    var query by rememberSaveable { mutableStateOf("") }
    var filter by rememberSaveable { mutableStateOf(CardFilter.ALL) }
    var sort by rememberSaveable { mutableStateOf(CardSort.DUE) }
    var pick by rememberSaveable { mutableStateOf(cardId) }
    var editor by remember { mutableStateOf<Editor?>(null) }
    var dialog by remember { mutableStateOf<DeckDialog?>(null) }
    val c = Impala.colors
    val scope = rememberCoroutineScope()

    val entry = data?.overview?.decks?.find { it.name == deck }
    // Gelöscht, archiviert oder umbenannt: zurück.
    LaunchedEffect(data, entry) { if (deck != null && data != null && entry == null) onBack() }

    val cards = all?.filter { deck == null || it.card.deck == deck || it.card.deck.startsWith(deck + DECK_SEP) }
    val now = remember(cards) { Instant.now() }
    val found = remember(cards, query) {
        val q = query.trim().lowercase()
        cards.orEmpty().filter { q.isEmpty() || (it.frontText + "\n" + it.backText).lowercase().contains(q) }
    }
    // Nach Stapel gruppiert, darin sortiert.
    val shown = remember(found, filter, sort, now) {
        val collator = Collator.getInstance(Locale.GERMAN)
        val visible = found.filter { filter.test(it, now) }
        // Nur die Stapelnamen nach deutscher Regel vergleichen, nicht jedes Kartenpaar: Das bremste jeden Buchstaben der Suche.
        val place = visible.map { it.card.deck }.distinct().sortedWith(collator).withIndex().associate { it.value to it.index }
        visible.sortedWith(compareBy<BrowserCard> { place[it.card.deck] }.then(sort.order))
    }
    val rows: List<Any> = remember(shown, deck) {
        buildList {
            var last = deck
            for (b in shown) {
                if (b.card.deck != last) add(b.card.deck)
                last = b.card.deck
                add(b)
            }
        }
    }

    BoxWithConstraints(modifier.fillMaxSize().background(c.panel)) {
        val wide = maxWidth >= 700.dp
        val picked = cards?.find { it.card.id == pick } ?: if (wide) shown.firstOrNull() else null
        val list = rememberLazyListState()
        // Aus dem Diagramm gewählte Karte sichtbar machen.
        LaunchedEffect(cardId, rows.isNotEmpty()) {
            val at = rows.indexOfFirst { it is BrowserCard && it.card.id == cardId }
            if (at >= 0) list.scrollToItem(at)
        }
        Column(Modifier.fillMaxSize()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = Space.s1, vertical = Space.s1), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onBack, Modifier.size(48.dp)) {
                    Icon(painterResource(R.drawable.ic_i_chevron_left), "Zurück", Modifier.size(20.dp))
                }
                Column(Modifier.weight(1f)) {
                    Text(entry?.label ?: "Alle Karten", style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    val total = cardsText(entry?.total?.toInt() ?: cards?.size ?: 0)
                    Text(
                        if (entry != null && entry.learnedToday > 0uL) "$total, ${entry.learnedToday} heute gelernt" else total,
                        fontSize = TextSize.sm, color = c.text2, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
                IconButton({ editor = Editor(null, deck) }, Modifier.size(48.dp)) {
                    Icon(painterResource(R.drawable.ic_i_plus), "Neue Karte", Modifier.size(20.dp))
                }
                if (entry != null) {
                    DeckMenu(entry.name, deckMenuActions(entry.name, decks, {}, { onStats(entry.name) }) { dialog = it }, withBrowse = false)
                    queue?.let { q ->
                        Box(Modifier.padding(end = Space.s2)) {
                            StudyButton(
                                entry.name, q.dueNow.isNotEmpty(), entry.learnedToday.toInt(), entry.total.toInt(),
                                if (q.done) q.heldBack.toInt() else 0, onStart,
                            ) { decks.more(entry.name) { onStart(StudyStart(entry.name)) } }
                        }
                    }
                }
            }
            if (all == null) {
                Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) { LoadingIndicator() }
                return@Column
            }
            if (cards.isNullOrEmpty()) {
                Column(Modifier.weight(1f).fillMaxWidth(), Arrangement.Center, Alignment.CenterHorizontally) {
                    Text("Hier gibt es noch keine Karten.", fontSize = TextSize.md, color = c.text2)
                    TintButton({ editor = Editor(null, deck) }, Modifier.padding(top = Space.s3)) { TintLabel("Neue Karte") }
                }
                return@Column
            }
            Row(Modifier.weight(1f).fillMaxWidth().padding(horizontal = Space.s4), horizontalArrangement = Arrangement.spacedBy(Space.s6)) {
                // Pfeiltasten wählen die nächste Karte (wie in der PWA).
                val step = { by: Int ->
                    val at = (shown.indexOfFirst { it.card.id == picked?.card?.id } + by).coerceIn(0, shown.lastIndex)
                    pick = shown[at].card.id
                    scope.launch { list.scrollToItem(maxOf(0, rows.indexOf(shown[at]) - 2)) }
                }
                Column(
                    Modifier.weight(1f).onPreviewKeyEvent { e ->
                        val by = when (e.key) { Key.DirectionDown -> 1; Key.DirectionUp -> -1; else -> 0 }
                        if (by == 0 || !wide || shown.isEmpty()) return@onPreviewKeyEvent false
                        if (e.type == KeyEventType.KeyDown) step(by)
                        true
                    },
                ) {
                    Row(Modifier.fillMaxWidth().padding(bottom = Space.s2), Arrangement.spacedBy(Space.s2), Alignment.CenterVertically) {
                        OutlinedTextField(
                            query, { query = it }, Modifier.weight(1f), singleLine = true, shape = RoundedCornerShape(Radius.md),
                            placeholder = { Text("Suchen") },
                        )
                        FilterMenu(found, filter, sort, now, { filter = it; pick = null }, { sort = it })
                    }
                    LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = PaddingValues(bottom = AiButtonSpace)) {
                        items(rows.size, key = { i -> (rows[i] as? BrowserCard)?.card?.id ?: "h:${rows[i]}" }) { i ->
                            val row = rows[i]
                            if (row is BrowserCard) CardRow(row, row.card.id == picked?.card?.id, now) { pick = row.card.id }
                            else (row as String).let { name -> DeckHeading(name, deck) { onOpenDeck(name) } }
                        }
                        if (shown.isEmpty()) item { Text("Keine Karte gefunden.", Modifier.padding(Space.s3), fontSize = TextSize.sm, color = c.text2) }
                    }
                }
                if (wide) Box(Modifier.weight(1.1f).padding(bottom = Space.s4)) {
                    picked?.let { b ->
                        CardDetail(
                            store, b, onEdit = { editor = Editor(b.card.id, b.card.deck) },
                            onSuspend = { vm.setSuspended(b.card, !b.card.suspended) }, onTrash = { pick = null; vm.trash(b.card) },
                            modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.xl)).background(c.text.copy(alpha = 0.05f)),
                        )
                    }
                }
            }
        }
        if (!wide && picked != null && editor == null) {
            ModalBottomSheet({ pick = null }, containerColor = c.panel) {
                CardDetail(
                    store, picked, onEdit = { editor = Editor(picked.card.id, picked.card.deck) },
                    onSuspend = { vm.setSuspended(picked.card, !picked.card.suspended) }, onTrash = { pick = null; vm.trash(picked.card) },
                    modifier = Modifier.widthIn(max = 640.dp).fillMaxWidth(),
                )
            }
        }
    }
    editor?.let { e -> CardEditorSheet(store, e.cardId, e.deck, onDismiss = { editor = null }) }
    DeckDialogs(dialog, { dialog = null }, store, decks)
    error?.let { ErrorDialog(it, vm::dismissError) }
    deckError?.let { ErrorDialog(it, decks::dismissError) }
}
