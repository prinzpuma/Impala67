package org.impala67.app.notes

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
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
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.library.FilterChipItem
import org.impala67.app.library.LibFilterChips
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space
import uniffi.impala_ffi.ImpalaCore
import uniffi.impala_ffi.Trash

/** Papierkorb lesen, Einträge wiederherstellen und endgültig löschen (in der PWA: Ansicht „Papierkorb“). */
class TrashViewModel(private val store: ImpalaStore) : ViewModel() {
    val trash: StateFlow<Trash?> = store.query(viewModelScope, { Touches.pagesMeta(it) || Touches.cards(it) }) { it.trash() }

    /** [action] am Kern ausführen, danach [done] melden (`null`: nichts zu melden). */
    fun run(onToast: (String) -> Unit, done: String?, action: (ImpalaCore) -> Unit) {
        viewModelScope.launch {
            runCatching { store.write(action) }
                .onSuccess { done?.let(onToast) }
                .onFailure {
                    Log.w("TrashViewModel", "Papierkorb-Aktion fehlgeschlagen", it)
                    onToast("Das hat nicht geklappt.")
                }
        }
    }
}

/** Eintrag im Papierkorb samt dem, was die Knöpfe tun. */
private class TrashItem(
    val key: String,
    val title: String,
    val meta: String,
    val icon: @Composable () -> Unit,
    /** Rückfrage vor dem endgültigen Löschen. */
    val question: String,
    val restored: String?,
    val restore: (ImpalaCore) -> Unit,
    val delete: (ImpalaCore) -> Unit,
)

private class TrashGroup(val id: String, val label: String, val items: List<TrashItem>)

private fun groups(trash: Trash): List<TrashGroup> = listOf(
    TrashGroup("pages", "Seiten", trash.pages.map { (page, at) ->
        TrashItem(
            "p:" + page.id, pageTitle(page), "gelöscht " + formatDate(at), { PageGlyph(page) },
            "„${pageTitle(page)}“ endgültig löschen?", null, { it.restorePage(page.id) }, { it.deletePageForever(page.id) },
        )
    }),
    TrashGroup("decks", "Stapel", trash.decks.map { (name, cards, at) ->
        TrashItem(
            "d:$name", name + if (cards > 0uL) " · " + cardsText(cards) else "", "gelöscht " + formatDate(at), { CardsGlyph() },
            "Stapel „$name“ endgültig löschen?" + if (cards > 0uL) " ${cardsText(cards)} ${if (cards == 1uL) "wird" else "werden"} unwiderruflich entfernt." else "",
            "Stapel wiederhergestellt.", { it.restoreDeck(name) }, { it.deleteDeck(name) },
        )
    }),
    TrashGroup("cards", "Karten", trash.cards.map { (id, preview, deck, at) ->
        TrashItem(
            "c:$id", preview, "$deck · gelöscht " + formatDate(at), { CardsGlyph() },
            "Karte „$preview“ endgültig löschen?", "Karte wiederhergestellt.", { it.restoreCard(id) }, { it.deleteCard(id) },
        )
    }),
).filter { it.items.isNotEmpty() }

private fun cardsText(n: ULong) = if (n == 1uL) "1 Karte" else "$n Karten"

private const val NO_WAY_BACK = " Das kann nicht rückgängig gemacht werden."

/**
 * Papierkorb wie `renderTrash` der PWA: Seiten, Stapel und einzelne Karten mit Filter, wiederherstellen oder
 * endgültig löschen (mit Rückfrage), alles auf einmal leeren.
 */
// funktion: shell.papierkorb-filter
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun TrashScreen(store: ImpalaStore, onToast: (String) -> Unit, modifier: Modifier = Modifier) {
    val vm: TrashViewModel = viewModel { TrashViewModel(store) }
    val trash by vm.trash.collectAsStateWithLifecycle()
    var filter by rememberSaveable { mutableStateOf(ALL) }
    var purging by remember { mutableStateOf<TrashItem?>(null) }
    var confirmEmpty by remember { mutableStateOf(false) }
    val c = Impala.colors
    val groups = remember(trash) { trash?.let(::groups) }
    val total = groups.orEmpty().sumOf { it.items.size }

    Box(modifier.fillMaxSize().background(c.panel), contentAlignment = Alignment.TopCenter) {
        if (groups == null) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { LoadingIndicator() }
            return@Box
        }
        // Letzter Eintrag der gewählten Gruppe weg: wieder alles zeigen statt einer leeren Liste.
        val active = filter.takeIf { id -> groups.any { it.id == id } } ?: ALL
        LazyColumn(Modifier.widthIn(max = 720.dp).fillMaxSize().padding(horizontal = Space.s4)) {
            item(key = "head") {
                Row(
                    Modifier.fillMaxWidth().padding(top = Space.s4, bottom = Space.s2),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Space.s3),
                ) {
                    Text(
                        "Seiten, Stapel und Karten — wiederherstellbar, bis du sie endgültig löschst.",
                        Modifier.weight(1f), color = c.text2, fontSize = 13.sp,
                    )
                    if (total > 0) {
                        TextButton(onClick = { confirmEmpty = true }) {
                            Text("Papierkorb leeren", color = c.danger, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
            }
            if (total == 0) {
                item(key = "empty") { EmptyState("Der Papierkorb ist leer.") }
                return@LazyColumn
            }
            item(key = "filter") {
                val chips = listOf(FilterChipItem(ALL, "Alle", total)) + groups.map { FilterChipItem(it.id, it.label, it.items.size) }
                LibFilterChips(chips, active, compact = false) { filter = it }
            }
            for (group in groups) {
                if (active != ALL && active != group.id) continue
                item(key = group.id) { SectionLabel(group.label) }
                item(key = group.id + ":rows") {
                    RowGroup {
                        group.items.forEachIndexed { index, item ->
                            if (index > 0) RowDivider(inset = 14.dp)
                            TrashRow(item, onRestore = { vm.run(onToast, item.restored, item.restore) }, onPurge = { purging = item })
                        }
                    }
                }
            }
        }
    }

    purging?.let { item ->
        ConfirmDialog(
            title = "Endgültig löschen",
            text = item.question + NO_WAY_BACK,
            confirmLabel = "Löschen",
            onConfirm = {
                vm.run(onToast, null, item.delete)
                purging = null
            },
            onDismiss = { purging = null },
        )
    }
    if (confirmEmpty) {
        ConfirmDialog(
            title = "Papierkorb leeren",
            text = (if (total == 1) "Das eine Element" else "Alle $total Elemente") + " im Papierkorb endgültig löschen?" + NO_WAY_BACK,
            confirmLabel = "Endgültig löschen",
            onConfirm = {
                vm.run(onToast, "Papierkorb geleert.") { it.emptyTrash() }
                confirmEmpty = false
            },
            onDismiss = { confirmEmpty = false },
        )
    }
}

private const val ALL = "all"

@Composable
private fun CardsGlyph() = Icon(painterResource(R.drawable.ic_i_cards), null, Modifier.size(18.dp), tint = Impala.colors.text2)

/** Zeile im Papierkorb: Titel mit Datum, darunter „Wiederherstellen“ und „Endgültig löschen“. */
@Composable
private fun TrashRow(item: TrashItem, onRestore: () -> Unit, onPurge: () -> Unit) {
    val c = Impala.colors
    Column(Modifier.fillMaxWidth().padding(start = 14.dp, end = 6.dp, top = 10.dp, bottom = 6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s3)) {
            item.icon()
            Column(Modifier.weight(1f)) {
                Text(
                    item.title, color = c.text, fontSize = 15.sp, fontWeight = FontWeight.SemiBold,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                MetaText(item.meta)
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            TextButton(onClick = onRestore) { Text("Wiederherstellen", color = c.text, fontSize = 13.sp) }
            TextButton(onClick = onPurge) { Text("Endgültig löschen", color = c.danger, fontSize = 13.sp) }
        }
    }
}
