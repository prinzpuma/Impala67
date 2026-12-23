package org.impala67.app.study

import androidx.compose.animation.animateContentSize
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
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.study.transfer.CardExportDialog
import org.impala67.app.study.transfer.CardImportDialog
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.LocalAppearance
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.DeckEntry

/**
 * Startseite der Karteikarten (`ankiOverviewHtml` in web/anki-overview.js): der heutige Tag, das Diagramm
 * und je Hauptstapel eine ruhige Fläche. Alle Zahlen liefert `cardsOverview` im Kern.
 * [onStart] startet das Lernen, [onBrowse] öffnet die Karten (optional mit
 * gewählter Karte).
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun StudyScreen(
    store: ImpalaStore,
    onStart: (StudyStart) -> Unit,
    onBrowse: (deck: String?, card: String?) -> Unit,
    modifier: Modifier = Modifier,
    /** Statistik eines Stapels (`null`: alle). */
    onStats: (String?) -> Unit = {},
    onArchive: (() -> Unit)? = null,
    onToast: (String) -> Unit = {},
) {
    val vm = viewModel { StudyViewModel(store) }
    val data by vm.data.collectAsStateWithLifecycle()
    val diagram by vm.diagram.collectAsStateWithLifecycle()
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
    val overview = d.overview
    val hasDecks = overview.decks.isNotEmpty()
    // Ein leerer Stapel „Standard“ wird ausgeblendet.
    val shown = remember(d) {
        overview.decks.filter { it.name != DEFAULT_DECK || it.total > 0uL }
    }
    val groups = remember(shown, d.collapsed) { groupByRoot(flattenDecks(shown, d.collapsed)) }
    val tops = overview.decks.filter { it.depth == 0 && it.total > 0uL }
    val compact = LocalAppearance.current.compact
    val surface = Impala.colors.text.copy(alpha = 0.05f).compositeOver(Impala.colors.panel)
    BoxWithConstraints(modifier.fillMaxSize().background(Impala.colors.panel)) {
        val narrow = maxWidth < 520.dp
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                .padding(horizontal = if (narrow) Space.s4 else 40.dp)
                .padding(top = if (compact || narrow) Space.s4 else 40.dp, bottom = if (narrow) 48.dp else 80.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Column(Modifier.widthIn(max = 720.dp).fillMaxWidth()) {
                DayHeader(
                    overview.today, hasDecks,
                    total = tops.sumOf { it.total.toInt() }, onStart = onStart,
                    onMore = { vm.more(null) { onStart(StudyStart(null)) } },
                    onNewDeck = { dialog = DeckDialog.New }, onNewCard = { dialog = DeckDialog.NewCard(null) },
                    onImport = { transfer = "import" },
                )
                diagram?.takeIf { tops.isNotEmpty() }?.let { data ->
                    CardDiagram(
                        data, tops,
                        onOpen = { card ->
                            val top = card.deck.substringBefore(DECK_SEP)
                            onBrowse(if (overview.decks.any { it.name == top }) top else card.deck, card.id)
                        },
                        modifier = Modifier.padding(top = if (compact) Space.s2 else Space.s5),
                    )
                }
                // Immer da: Von hier aus sind auch Import, Statistik und Archiv erreichbar.
                Row(Modifier.fillMaxWidth().padding(top = if (compact) Space.s3 else Space.s6, bottom = Space.s1), verticalAlignment = Alignment.CenterVertically) {
                    Text("Stapel", Modifier.weight(1f), fontSize = TextSize.md, fontWeight = FontWeight.SemiBold, color = Impala.colors.text)
                    HeadButton(R.drawable.ic_i_search, "Alle Karten durchsuchen") { onBrowse(null, null) }
                    HeadButton(R.drawable.ic_i_plus, "Neue Karte") { dialog = DeckDialog.NewCard(null) }
                    MoreMenu(
                        onNewDeck = { dialog = DeckDialog.New }, onOptions = { dialog = DeckDialog.Options(null) },
                        onImport = { transfer = "import" }, onExport = { transfer = "export" },
                        onStats = { onStats(null) }, onArchive = onArchive,
                    )
                }
                Column(verticalArrangement = Arrangement.spacedBy(if (compact) Space.s1 else Space.s2)) {
                    groups.forEach { rows ->
                        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.lg)).background(surface).animateContentSize()) {
                            rows.forEachIndexed { i, e ->
                                if (i == 1) HorizontalDivider(Modifier.padding(start = Space.s4), color = Impala.colors.edgeSoft)
                                DeckRow(
                                    e, onOpen = { onBrowse(e.name, null) }, onStudy = { onStart(StudyStart(e.name)) }, onToggle = { vm.toggle(e) },
                                    menu = deckMenuActions(e.name, vm, { onBrowse(e.name, null) }, { onStats(e.name) }) { dialog = it },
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
    IconButton(onClick, Modifier.size(48.dp)) {
        Icon(painterResource(icon), label, Modifier.size(20.dp), tint = Impala.colors.text2)
    }
}

/** „⋯“ der Startseite: neuer Stapel, Lernoptionen, Import, Export, Statistik, Archiv. */
@Composable
private fun MoreMenu(
    onNewDeck: () -> Unit,
    onOptions: () -> Unit,
    onImport: () -> Unit,
    onExport: () -> Unit,
    onStats: (() -> Unit)?,
    onArchive: (() -> Unit)?,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        HeadButton(R.drawable.ic_i_dots, "Mehr") { open = true }
        DropdownMenu(open, { open = false }, shape = MaterialTheme.shapes.large) {
            @Composable
            fun item(text: String, icon: Int, action: () -> Unit) = DropdownMenuItem(
                text = { Text(text) },
                leadingIcon = { Icon(painterResource(icon), null, Modifier.size(18.dp), tint = Impala.colors.text2) },
                onClick = { open = false; action() },
            )
            item("Neuer Stapel", R.drawable.ic_i_layers, onNewDeck)
            item("Lernoptionen", R.drawable.ic_i_sliders, onOptions)
            item("Importieren", R.drawable.ic_i_download, onImport)
            item("Exportieren", R.drawable.ic_i_upload, onExport)
            if (onStats != null || onArchive != null) HorizontalDivider(color = Impala.colors.edgeSoft)
            onStats?.let { item("Statistik", R.drawable.ic_i_chart, it) }
            onArchive?.let { item("Archiv", R.drawable.ic_i_archive, it) }
        }
    }
}
