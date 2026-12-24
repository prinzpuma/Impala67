package org.impala67.app.graph

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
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
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.study.deckLabel
import org.impala67.app.ui.theme.FachColors
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Literata
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.GraphKind
import uniffi.impala_ffi.GraphLinkKind
import uniffi.impala_ffi.GraphMap
import uniffi.impala_ffi.GraphNode
import uniffi.impala_ffi.GraphRegion
import uniffi.impala_ffi.GraphTopicChoice

/** Details zum gewählten Ort ([node]) oder zur Region, mit Lernen, Öffnen und Bearbeiten (`.graph-panel`). */
@Composable
internal fun Panel(
    map: GraphMap, node: Int?, region: Int?, vm: GraphViewModel, topics: List<GraphTopicChoice>,
    onPick: (Picked) -> Unit, onStudyDeck: (String?) -> Unit, onOpenPage: (String) -> Unit, modifier: Modifier, bottom: Dp,
) = Floating(modifier) {
    val n = node?.let(map.nodes::get)
    val r = region?.let(map.regions::get)
    val path = if (n != null) listOf(map.regions[n.island.toInt()], map.regions[n.area.toInt()]) else listOfNotNull(r?.parent?.let { map.regions[it.toInt()] })
    key(vm.picked) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(start = Space.s4, end = Space.s4, bottom = bottom)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
                    path.filter { it.name.isNotEmpty() }.forEachIndexed { i, p ->
                        if (i > 0) Text("›", Modifier.padding(horizontal = Space.s1_5), color = Impala.colors.text2, fontSize = TextSize.xs)
                        Text(
                            p.name, Modifier.weight(1f, fill = false).clickable { onPick(Picked(region = p.id)) }.padding(vertical = Space.s2),
                            color = Impala.colors.accent, fontSize = TextSize.xs, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                Box(Modifier.padding(top = Space.s1)) { IconKey(R.drawable.ic_i_x, "Details schließen") { vm.pick(null) } }
            }
            Text(n?.title ?: r?.name.orEmpty(), Modifier.padding(bottom = Space.s2), fontFamily = Literata, fontSize = TextSize.lg, fontWeight = FontWeight.SemiBold)
            when {
                region != null -> RegionDetails(map, region, vm.view, onPick)
                node == null -> Unit
                vm.view == GraphView.TOPICS -> SkillDetails(map, node, vm, topics, onPick, onStudyDeck)
                else -> PageDetails(map, node, onPick, onOpenPage)
            }
        }
    }
}

@Composable
private fun ColumnScope.RegionDetails(map: GraphMap, i: Int, view: GraphView, onPick: (Picked) -> Unit) {
    val r = map.regions[i]
    val topics = view == GraphView.TOPICS
    val nodes = map.nodes.filter { it.area.toInt() == i || it.island.toInt() == i }
    if (topics) {
        val due = nodes.sumOf { it.due }
        Meter(r.value, FachColors[r.color.toInt()])
        Info(listOfNotNull("${percent(r.value)} sitzt", "$due fällig".takeIf { due > 0u }, count(r.count, "Unterthema", "Unterthemen")).joinToString(" · "))
    } else Info(count(r.count, "Seite", "Seiten"))
    val areas = if (r.parent == null) map.regions.filter { it.parent?.toInt() == i && it.name.isNotEmpty() } else emptyList()
    if (areas.size > 1 || (areas.isNotEmpty() && !topics)) {
        Heading(if (topics) "Themen" else "Ordner")
        areas.forEach { RegionRow(it, view, island = false, onPick) }
    }
    if (areas.size < 2) Nodes(if (topics) "Unterthemen" else "Seiten", if (topics) nodes.sortedWith(byNeed) else nodes, onPick)
}

@Composable
private fun ColumnScope.SkillDetails(
    map: GraphMap, i: Int, vm: GraphViewModel, topics: List<GraphTopicChoice>, onPick: (Picked) -> Unit, onStudyDeck: (String?) -> Unit,
) {
    val c = Impala.colors
    val n = map.nodes[i]
    val related = map.linked(i, GraphLinkKind.BRIDGE, out = true) + map.linked(i, GraphLinkKind.BRIDGE, out = false)
    if (n.description.isNotEmpty()) Info(n.description)
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(Space.s2), Alignment.CenterVertically) {
        KindMark(n.kind)
        Text(n.kind.label, Modifier.weight(1f), fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold)
        if (n.rated > 0u) Text(percent(n.value), fontSize = TextSize.sm)
    }
    if (n.kind == GraphKind.GAP) Info("Dazu hast du noch keine Karte.", Modifier.padding(top = Space.s2))
    else {
        Meter(n.value, c.tone(n.kind))
        Info((if (n.due > 0u) "${n.due} fällig · " else "") + "${n.rated} von ${count(n.cards, "Karte", "Karten")} gelernt")
        Button({ onStudyDeck(n.deck?.takeIf { it != "Standard" }) }, Modifier.fillMaxWidth()) {
            Text("Stapel „${deckLabel(n.deck.orEmpty())}“ lernen", maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
    Nodes("Voraussetzungen", map.linked(i, GraphLinkKind.PREREQ, out = false), onPick)
    Nodes("Baut darauf auf", map.linked(i, GraphLinkKind.PREREQ, out = true), onPick)
    Nodes("Verwandt", related, onPick)
    val synth = vm.synth
    if (synth != null) Question(synth, vm)
    else if (related.isNotEmpty() && n.kind != GraphKind.GAP) FilledTonalButton({ vm.ask(n, related[0]) }, Modifier.fillMaxWidth().padding(top = Space.s2)) {
        Text("Frage zu „${related[0].title}“ erstellen", maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
    if (vm.editing) Edit(n, map.regions[n.area.toInt()].id, topics, vm)
    else TextButton({ vm.editing = true }, Modifier.padding(top = Space.s2)) {
        Icon(painterResource(R.drawable.ic_i_pen), null, Modifier.padding(end = Space.s2).size(14.dp))
        Text("Bearbeiten")
    }
}

@Composable
private fun ColumnScope.PageDetails(map: GraphMap, i: Int, onPick: (Picked) -> Unit, onOpenPage: (String) -> Unit) {
    val n = map.nodes[i]
    Button({ onOpenPage(n.id) }, Modifier.fillMaxWidth()) { Text(if (n.kind == GraphKind.HEFT) "Heft öffnen" else "Seite öffnen") }
    Nodes("Erwähnt", map.linked(i, GraphLinkKind.MENTION, out = true), onPick)
    Nodes("Erwähnt in", map.linked(i, GraphLinkKind.MENTION, out = false), onPick)
}

@Composable
private fun Question(synth: Synth, vm: GraphViewModel) {
    val c = Impala.colors
    Column(
        Modifier.fillMaxWidth().padding(top = Space.s4).clip(RoundedCornerShape(Radius.md)).background(c.surface).padding(Space.s3),
        Arrangement.spacedBy(Space.s2),
    ) {
        if (synth.busy) Text("Verbindungsfrage wird erstellt …", color = c.text2, fontSize = TextSize.sm)
        synth.error?.let { Text(it, fontSize = TextSize.sm) }
        synth.question?.let { q ->
            Text(q.frage, fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold)
            if (q.antwort.isNotEmpty()) Text(q.antwort, color = c.text2, fontSize = TextSize.sm)
            TextButton(vm::keepQuestion, enabled = !synth.saved) { Text(if (synth.saved) "Als Karte gespeichert" else "Als Karte speichern") }
        }
    }
}

@Composable
private fun Edit(n: GraphNode, topicId: String, topics: List<GraphTopicChoice>, vm: GraphViewModel) {
    var title by remember(n.id) { mutableStateOf(n.title) }
    var topic by remember(n.id) { mutableStateOf(topicId) }
    var menu by remember { mutableStateOf(false) }
    Heading("Bearbeiten")
    Column(verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        OutlinedTextField(title, { title = it.take(60) }, Modifier.fillMaxWidth(), label = { Text("Name") }, singleLine = true)
        Box {
            OutlinedButton({ menu = true }, Modifier.fillMaxWidth()) {
                Text(topics.firstOrNull { it.id == topic }?.label ?: "Thema wählen", maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            DropdownMenu(menu, { menu = false }) {
                topics.forEach { t -> DropdownMenuItem({ Text(t.label) }, { topic = t.id; menu = false }) }
            }
        }
        Button({ vm.saveSkill(n.id, title, topic) }, Modifier.fillMaxWidth()) { Text("Speichern") }
        OutlinedButton({ vm.startLink(prereq = true) }, Modifier.fillMaxWidth()) { Text("Ist Voraussetzung für …") }
        OutlinedButton({ vm.startLink(prereq = false) }, Modifier.fillMaxWidth()) { Text("Verwandt mit …") }
    }
}

/** Verbundene Orte: mit [out] die Ziele, sonst die Ausgangspunkte. */
private fun GraphMap.linked(i: Int, kind: GraphLinkKind, out: Boolean): List<GraphNode> =
    edges.filter { it.kind == kind && (if (out) it.a else it.b).toInt() == i }.map { nodes[(if (out) it.b else it.a).toInt()] }

@Composable
private fun Nodes(title: String, nodes: List<GraphNode>, onPick: (Picked) -> Unit) {
    if (nodes.isEmpty()) return
    Heading(title)
    nodes.forEach { NodeRow(it, onPick) }
}

@Composable
private fun Heading(text: String) =
    Text(text, Modifier.padding(top = Space.s5, bottom = Space.s1), color = Impala.colors.text2, fontSize = TextSize.xs, fontWeight = FontWeight.SemiBold)

@Composable
private fun Info(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier.padding(bottom = Space.s3), color = Impala.colors.text2, fontSize = TextSize.sm)

@Composable
private fun Meter(value: Float, tone: Color) =
    Box(Modifier.fillMaxWidth().padding(vertical = Space.s2).height(6.dp).clip(CircleShape).background(Impala.colors.surfaceActive)) {
        Box(Modifier.fillMaxHeight().fillMaxWidth(value.coerceIn(0f, 1f)).background(tone))
    }
