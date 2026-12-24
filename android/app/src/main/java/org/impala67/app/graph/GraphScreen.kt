package org.impala67.app.graph

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import org.impala67.app.core.ImpalaStore
import org.impala67.app.settings.DevicePrefs
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space

/** Platz des KI-Knopfs unten rechts (`DeskShell`), den die Bedienung frei lässt. */
private val AiButton = 64.dp

/**
 * Wissensgraph als Landkarte (web/graph.js): „Themen“ aus der KI-Analyse mit Lernstand und „Seiten“ mit ihren
 * Erwähnungen. Kopfzeile, Suche, Legende und Details schweben über der Karte; schmal kommen die Details von unten.
 */
@Composable
fun GraphScreen(
    store: ImpalaStore,
    prefs: DevicePrefs,
    onStudyDeck: (String?) -> Unit,
    onOpenPage: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val vm = viewModel { GraphViewModel(store, prefs) }
    val topics by vm.topics.collectAsStateWithLifecycle()
    val pages by vm.pages.collectAsStateWithLifecycle()
    val loaded = if (vm.view == GraphView.TOPICS) topics else pages
    val scope = rememberCoroutineScope()
    val calm = Impala.appearance.reduceMotion
    // Je Ansicht ein eigener Ausschnitt
    val view = remember(vm.view, calm) { GraphMapState(scope, calm) }
    val map = loaded?.map
    // Schon beim Aufbau, sonst passte die Auswahl unten für ein Bild nicht zur alten Karte
    val state = remember(view, map) { view.apply { show(map, keep = true) } }
    val node = vm.picked?.node?.let { id -> map?.nodes?.indexOfFirst { it.id == id } }?.takeIf { it >= 0 }
    val region = vm.picked?.region?.let { id -> map?.regions?.indexOfFirst { it.id == id } }?.takeIf { it >= 0 }
    var target by remember { mutableStateOf<Picked?>(null) }
    val status = vm.shownStatus(loaded)
    val focus = LocalFocusManager.current

    BackHandler(vm.searching || vm.linking != null || vm.picked != null) {
        when {
            vm.searching -> { focus.clearFocus(); vm.closeSearch() }
            vm.linking != null -> vm.dismissStatus()
            else -> vm.pick(null)
        }
    }

    BoxWithConstraints(modifier.fillMaxSize()) {
        val narrow = maxWidth < 760.dp
        val open = node != null || region != null
        val sheet = maxHeight * 0.46f
        state.insets = MapInsets(
            left = 24f,
            top = (if (narrow) 128f else 76f) + if (status != null) 48 else 0,
            right = if (open && !narrow) 372f else 24f,
            bottom = if (!narrow) 84f else if (open) sheet.value + 16 else 148f,
        )
        // Aus Listen und Suche fliegt die Karte zum Ziel, beim Tippen auf einen Ort nur, wenn das Blatt ihn verdeckt
        fun go(next: Picked, fly: Boolean = true) {
            focus.clearFocus()
            vm.closeSearch()
            vm.pick(next)
            if (fly && vm.picked == next) target = next
        }
        // Erst nach dem Aufklappen der Details stimmen die verdeckten Ränder
        LaunchedEffect(target) {
            if (target?.node != null) node?.let(state::toNode) else if (target != null) region?.let(state::toRegion)
            target = null
        }
        // Umsortiert oder von woanders zurück: der gewählte Ort bleibt im Blick
        LaunchedEffect(map) { node?.let(state::toNode) }

        val match = if (vm.filter == null && vm.query.isBlank()) null else vm::matches
        GraphCanvas(
            state, MapFocus(node, region, match),
            onTap = { hit ->
                when {
                    map == null -> Unit
                    hit.node != null -> go(Picked(node = map.nodes[hit.node].id), fly = narrow)
                    vm.linking != null -> Unit
                    hit.region != null -> go(Picked(region = map.regions[hit.region].id))
                    else -> { focus.clearFocus(); vm.closeSearch(); vm.pick(null) }
                }
            },
        )
        if (loaded != null && map == null) EmptyMap(vm, Modifier.align(Alignment.Center))

        if (map != null) {
            if (narrow) {
                if (!open) Column(Modifier.align(Alignment.BottomStart).fillMaxWidth().padding(Space.s3), verticalArrangement = Arrangement.spacedBy(Space.s2)) {
                    if (vm.linking == null) NextStep(map, Modifier.fillMaxWidth()) { go(Picked(node = it)) }
                    Legend(map, vm, vertical = false, Modifier.padding(end = AiButton))
                }
            } else {
                Legend(map, vm, vertical = true, Modifier.align(Alignment.BottomStart).padding(Space.s3))
                if (!open && vm.linking == null) NextStep(map, Modifier.align(Alignment.BottomCenter).padding(Space.s3).widthIn(max = 400.dp)) { go(Picked(node = it)) }
                if (!open) ZoomButtons(state, Modifier.align(Alignment.BottomEnd).padding(end = Space.s3, bottom = AiButton + Space.s2))
            }
            if (open) Panel(
                map, node, region, vm, loaded?.topics.orEmpty(), onPick = { go(it) }, onStudyDeck = onStudyDeck, onOpenPage = onOpenPage,
                modifier = if (narrow) Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(Space.s3).heightIn(max = sheet)
                else Modifier.align(Alignment.TopEnd).padding(top = 70.dp, end = Space.s3, bottom = AiButton + Space.s2).width(336.dp),
                // Das Blatt reicht unter den KI-Knopf, sein letzter Eintrag nicht
                bottom = if (narrow) AiButton else Space.s4,
            )
        }

        val results: @Composable (Modifier) -> Unit = { m ->
            if (vm.searching && map != null) SearchResults(map, vm, m) { go(it) }
        }
        if (narrow) Column(Modifier.fillMaxWidth().padding(Space.s3), verticalArrangement = Arrangement.spacedBy(Space.s2)) {
            TitleBar(vm, Modifier.fillMaxWidth())
            Tools(vm, map != null, Modifier.fillMaxWidth()) { first(map, vm)?.let { go(it) } }
            status?.let { StatusBar(it, vm) }
            results(Modifier.fillMaxWidth())
        } else Box(Modifier.fillMaxWidth().padding(Space.s3)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                TitleBar(vm)
                Tools(vm, map != null, Modifier.width(330.dp)) { first(map, vm)?.let { go(it) } }
            }
            status?.let { StatusBar(it, vm, Modifier.align(Alignment.TopCenter).padding(top = 58.dp)) }
            results(Modifier.align(Alignment.TopEnd).padding(top = 58.dp).width(330.dp))
        }
    }
}
