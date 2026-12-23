package org.impala67.app.study

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.study.transfer.CardExportDialog
import org.impala67.app.study.transfer.CardImportDialog
import org.impala67.app.ui.components.PanelCard
import org.impala67.app.ui.components.riseIn
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.DeckEntry

/**
 * Karteikarten-Übersicht (`ankiOverviewHtml` in web/anki-overview.js): der heutige Tag als Karte, darunter
 * je Hauptstapel eine Karte mit seinen Unterstapeln als Zeilen. Alle Zahlen liefert `cardsOverview` im Kern.
 * [onStudyDeck] startet das Lernen (`null`: alle Stapel), [onBrowse] öffnet den Kartenbrowser.
 * [onStudyMixed] (optional) zeigt „Gemischt“: fällige Karten aller Stapel durcheinander.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun StudyScreen(
    store: ImpalaStore,
    onStudyDeck: (deck: String?) -> Unit,
    onBrowse: (deck: String?) -> Unit,
    modifier: Modifier = Modifier,
    onStudyMixed: (() -> Unit)? = null,
    onStats: (() -> Unit)? = null,
    onArchive: (() -> Unit)? = null,
    /** Feynman-Lernmodus für einen Stapel (`null`: alle Stapel). */
    onFeynman: ((String?) -> Unit)? = null,
    onToast: (String) -> Unit = {},
) {
    val vm = viewModel { StudyViewModel(store) }
    val data by vm.data.collectAsStateWithLifecycle()
    val collapsed by vm.collapsed.collectAsStateWithLifecycle()
    val error by vm.error.collectAsStateWithLifecycle()
    var dialog by remember { mutableStateOf<DeckDialog?>(null) }
    var transfer by remember { mutableStateOf<String?>(null) }
    when (transfer) {
        "import" -> CardImportDialog(store, null, onToast) { transfer = null }
        "export" -> CardExportDialog(store, onToast) { transfer = null }
    }
    val d = data
    if (d == null) {
        Box(modifier.fillMaxSize().background(Impala.colors.panel), contentAlignment = Alignment.Center) { LoadingIndicator() }
        return
    }
    val hasDecks = d.decks.isNotEmpty()
    val groups = remember(d, collapsed) { groupByRoot(flattenDecks(d.decks, collapsed)) }
    BoxWithConstraints(modifier.fillMaxSize().background(Impala.colors.panel)) {
        val narrow = maxWidth < 520.dp
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                .padding(horizontal = if (narrow) Space.s4 else 40.dp)
                .padding(top = if (narrow) Space.s4 else 48.dp, bottom = if (narrow) 48.dp else 80.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Column(Modifier.widthIn(max = 860.dp).fillMaxWidth()) {
                TodayCard(
                    d.today, hasDecks,
                    onStudy = { onStudyDeck(null) }, onMixed = onStudyMixed, onFeynman = onFeynman?.let { f -> { f(null) } },
                    onNewDeck = { dialog = DeckDialog.New }, onImport = { transfer = "import" }, modifier = Modifier.riseIn(0),
                )
                Row(
                    Modifier.fillMaxWidth().padding(top = Space.s6, bottom = Space.s1).riseIn(1),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("Stapel", Modifier.weight(1f), fontSize = TextSize.md, fontWeight = FontWeight.SemiBold, color = Impala.colors.text)
                    onStats?.let { HeadButton(R.drawable.ic_i_chart, "Statistik", it) }
                    onArchive?.let { HeadButton(R.drawable.ic_i_archive, "Archiv", it) }
                    NewMenu({ dialog = DeckDialog.New }, { transfer = "import" }, { transfer = "export" })
                }
                Column(Modifier.riseIn(2), verticalArrangement = Arrangement.spacedBy(Space.s3)) {
                    groups.forEach { rows ->
                        PanelCard(Modifier.fillMaxWidth()) {
                            rows.forEachIndexed { i, e ->
                                if (i > 0) HorizontalDivider(Modifier.padding(start = Space.s4), color = Impala.colors.edgeSoft)
                                DeckRow(
                                    e, narrow, onStudy = { onStudyDeck(e.name) }, onToggle = { vm.toggle(e.name) },
                                    menu = deckMenuActions(e.name, vm, { onBrowse(e.name) }, feynman = onFeynman?.takeIf { e.open }?.let { f -> { f(e.name) } }) { dialog = it },
                                )
                            }
                        }
                    }
                }
            }
        }
    }
    DeckDialogs(dialog, { dialog = null }, store, vm)
    error?.let { ErrorDialog(it, vm::dismissError) }
}

/** Hauptstapel mit seinen sichtbaren Unterstapeln je eine Gruppe. */
private fun groupByRoot(entries: List<DeckEntry>): List<List<DeckEntry>> {
    val groups = mutableListOf<MutableList<DeckEntry>>()
    for (e in entries) if (e.depth == 0 || groups.isEmpty()) groups += mutableListOf(e) else groups.last() += e
    return groups
}

@Composable
private fun HeadButton(icon: Int, label: String, onClick: () -> Unit) {
    IconButton(onClick, Modifier.size(44.dp)) {
        Icon(painterResource(icon), label, Modifier.size(20.dp), tint = Impala.colors.text2)
    }
}

/** „＋“ (`.anki-new` der PWA): neuer Stapel, Import, Export. */
@Composable
private fun NewMenu(onNewDeck: () -> Unit, onImport: () -> Unit, onExport: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        HeadButton(R.drawable.ic_i_plus, "Neu") { open = true }
        DropdownMenu(open, { open = false }, shape = MaterialTheme.shapes.large) {
            @Composable
            fun item(text: String, icon: Int, action: () -> Unit) = DropdownMenuItem(
                text = { Text(text) },
                leadingIcon = { Icon(painterResource(icon), null, Modifier.size(18.dp), tint = Impala.colors.text2) },
                onClick = { open = false; action() },
            )
            item("Neuer Stapel", R.drawable.ic_i_plus, onNewDeck)
            item("Importieren", R.drawable.ic_i_download, onImport)
            item("Exportieren", R.drawable.ic_i_upload, onExport)
        }
    }
}
