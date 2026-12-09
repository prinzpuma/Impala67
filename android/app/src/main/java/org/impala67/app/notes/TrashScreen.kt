package org.impala67.app.notes

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import android.util.Log
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space
import org.impala67.app.study.deckLabel
import uniffi.impala_ffi.CardInfo
import uniffi.impala_ffi.DeckInfo
import uniffi.impala_ffi.PageSummary
import uniffi.impala_ffi.markdownPlainText

/** Inhalt des Papierkorbs: Seiten, Wurzeln gelöschter Stapel und einzeln gelöschte Karten (Kern). */
data class TrashContent(val pages: List<PageSummary>, val decks: List<DeckInfo>, val cards: List<CardInfo>) {
    val total get() = pages.size + decks.size + cards.size
}

/** Papierkorb lesen, wiederherstellen und endgültig löschen (in der PWA: Ansicht „Papierkorb“). */
class TrashViewModel(private val store: ImpalaStore) : ViewModel() {
    val content: StateFlow<TrashContent?> = store.query(Touches.any(Touches.pagesMeta, Touches.cards)) {
        TrashContent(it.trashedPages(), it.trashedDecks(), it.orphanTrashedCards())
    }

    fun restore(id: String) = write { store.write { it.restorePage(id) } }
    fun restoreDeck(name: String) = write { store.write { it.restoreDeck(name) } }
    fun restoreCard(id: String) = write { store.write { it.restoreCard(id) } }

    fun deleteForever(id: String) = write { store.write { it.deletePageForever(id) } }
    fun deleteDeck(name: String) = write { store.write { it.deleteDeck(name) } }
    fun deleteCard(id: String) = write { store.write { it.deleteCard(id) } }

    fun emptyTrash() = write { store.write { it.emptyPageTrash(); it.emptyCardTrash() } }

    private fun write(block: suspend () -> Unit) = viewModelScope.launch {
        runCatching { block() }.onFailure { Log.w(TAG, "Papierkorb-Aktion fehlgeschlagen", it) }
    }

    private companion object {
        const val TAG = "TrashViewModel"
    }
}

/** Filter wie render.js `trash-filter`. */
private enum class TrashFilter(val label: String) { ALL("Alle"), PAGES("Seiten"), DECKS("Stapel"), CARDS("Karten") }

/** Endgültig zu löschendes Element (Rückfrage wie `data-deckpurge`/`data-cardpurge` der PWA). */
private sealed interface Purge {
    data class Page(val page: PageSummary) : Purge
    data class Deck(val deck: DeckInfo) : Purge
    data class Card(val card: CardInfo) : Purge
}

/**
 * Papierkorb: Seiten, Stapel und Karten wiederherstellen oder endgültig löschen (mit Bestätigung), nach Art
 * filtern und den ganzen Papierkorb leeren. Gelöschte Seiten lassen sich nicht öffnen (wie in der PWA),
 * daher nutzt der Bildschirm [onOpenPage] derzeit nicht.
 */
// funktion: shell.papierkorb-filter
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Suppress("UNUSED_PARAMETER")
@Composable
fun TrashScreen(store: ImpalaStore, onOpenPage: (String) -> Unit, modifier: Modifier = Modifier) {
    val vm: TrashViewModel = viewModel { TrashViewModel(store) }
    val content by vm.content.collectAsStateWithLifecycle()
    var filter by remember { mutableStateOf(TrashFilter.ALL) }
    var purging by remember { mutableStateOf<Purge?>(null) }
    var confirmEmpty by remember { mutableStateOf(false) }
    val c = Impala.colors

    Box(modifier.fillMaxSize().background(c.panel), contentAlignment = Alignment.TopCenter) {
        val t = content
        if (t == null) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { LoadingIndicator() }
            return@Box
        }
        val show = { f: TrashFilter, n: Int -> (filter == TrashFilter.ALL || filter == f) && n > 0 }
        LazyColumn(Modifier.widthIn(max = 720.dp).fillMaxSize().padding(horizontal = Space.s4)) {
            item {
                Row(
                    Modifier.fillMaxWidth().padding(top = Space.s4, bottom = Space.s2),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Space.s3),
                ) {
                    Text(
                        "Seiten, Stapel und Karten – wiederherstellbar, bis du sie endgültig löschst.",
                        Modifier.weight(1f), color = c.text2, fontSize = 13.sp,
                    )
                    if (t.total > 0) {
                        TextButton(onClick = { confirmEmpty = true }) {
                            Text("Papierkorb leeren", color = c.danger, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
            }
            if (t.total > 0) {
                item {
                    Row(Modifier.horizontalScroll(rememberScrollState()).padding(bottom = Space.s2), horizontalArrangement = Arrangement.spacedBy(Space.s2)) {
                        listOf(TrashFilter.ALL to t.total, TrashFilter.PAGES to t.pages.size, TrashFilter.DECKS to t.decks.size, TrashFilter.CARDS to t.cards.size)
                            .filter { (f, n) -> f == TrashFilter.ALL || n > 0 }
                            .forEach { (f, n) ->
                                FilterChip(selected = filter == f, onClick = { filter = f }, label = { Text("${f.label} ($n)") })
                            }
                    }
                }
            }
            if (!show(TrashFilter.PAGES, t.pages.size) && !show(TrashFilter.DECKS, t.decks.size) && !show(TrashFilter.CARDS, t.cards.size)) {
                item { EmptyState(if (t.total > 0) "Keine Einträge in diesem Filter." else "Der Papierkorb ist leer.") }
            }
            if (show(TrashFilter.PAGES, t.pages.size)) {
                item {
                    RowGroup {
                        t.pages.forEachIndexed { index, page ->
                            if (index > 0) RowDivider(inset = 14.dp)
                            TrashRow(
                                title = pageTitle(page), meta = "gelöscht " + formatDate(page.updated), glyph = { PageGlyph(page) },
                                onRestore = { vm.restore(page.id) }, onPurge = { purging = Purge.Page(page) },
                            )
                        }
                    }
                }
            }
            if (show(TrashFilter.DECKS, t.decks.size)) {
                item { SectionLabel("Stapel") }
                item {
                    RowGroup {
                        t.decks.forEachIndexed { index, deck ->
                            if (index > 0) RowDivider(inset = 14.dp)
                            TrashRow(
                                title = deckLabel(deck.name), meta = if (deck.cards > 0u) cardsText(deck.cards.toInt()) else "Stapel", glyph = {},
                                onRestore = { vm.restoreDeck(deck.name) }, onPurge = { purging = Purge.Deck(deck) },
                            )
                        }
                    }
                }
            }
            if (show(TrashFilter.CARDS, t.cards.size)) {
                item { SectionLabel("Karten") }
                item {
                    RowGroup {
                        t.cards.forEachIndexed { index, card ->
                            if (index > 0) RowDivider(inset = 14.dp)
                            TrashRow(
                                title = markdownPlainText(card.front).trim().ifEmpty { "(leer)" }, meta = deckLabel(card.deck), glyph = {},
                                onRestore = { vm.restoreCard(card.id) }, onPurge = { purging = Purge.Card(card) },
                            )
                        }
                    }
                }
            }
        }
    }

    purging?.let { p ->
        ConfirmDialog(
            title = "Endgültig löschen",
            text = when (p) {
                is Purge.Page -> "„${pageTitle(p.page)}“ endgültig löschen? Das kann nicht rückgängig gemacht werden."
                is Purge.Deck -> "Stapel „${deckLabel(p.deck.name)}“" +
                    (if (p.deck.cards > 0u) " samt ${cardsText(p.deck.cards.toInt())}" else "") + " wird unwiderruflich entfernt."
                is Purge.Card -> "Die Karte wird unwiderruflich entfernt."
            },
            confirmLabel = "Löschen",
            onConfirm = {
                when (p) {
                    is Purge.Page -> vm.deleteForever(p.page.id)
                    is Purge.Deck -> vm.deleteDeck(p.deck.name)
                    is Purge.Card -> vm.deleteCard(p.card.id)
                }
                purging = null
            },
            onDismiss = { purging = null },
        )
    }
    if (confirmEmpty) {
        ConfirmDialog(
            title = "Papierkorb leeren",
            text = "Alle ${content?.total ?: 0} Einträge im Papierkorb endgültig löschen? Das kann nicht rückgängig gemacht werden.",
            confirmLabel = "Endgültig löschen",
            onConfirm = {
                vm.emptyTrash()
                confirmEmpty = false
            },
            onDismiss = { confirmEmpty = false },
        )
    }
}

@Composable
private fun SectionLabel(text: String) {
    Text(text, Modifier.padding(top = Space.s4, bottom = Space.s1), color = Impala.colors.text2, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
}

private fun cardsText(n: Int) = if (n == 1) "1 Karte" else "$n Karten"

/** Zeile im Papierkorb: Titel mit Zusatz, darunter „Wiederherstellen“ und „Endgültig löschen“. */
@Composable
private fun TrashRow(title: String, meta: String, glyph: @Composable () -> Unit, onRestore: () -> Unit, onPurge: () -> Unit) {
    val c = Impala.colors
    Column(Modifier.fillMaxWidth().padding(start = 14.dp, end = 6.dp, top = 10.dp, bottom = 6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s3)) {
            glyph()
            Column(Modifier.weight(1f)) {
                Text(
                    title, color = c.text, fontSize = 15.sp, fontWeight = FontWeight.SemiBold,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                MetaText(meta)
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            TextButton(onClick = onRestore) { Text("Wiederherstellen", color = c.text, fontSize = 13.sp) }
            TextButton(onClick = onPurge) { Text("Endgültig löschen", color = c.danger, fontSize = 13.sp) }
        }
    }
}
