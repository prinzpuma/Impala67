package org.impala67.app.graph

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Literata
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.GraphKind
import uniffi.impala_ffi.GraphMap

/** Höhe schwebender Leisten und Zeilen: Kompakt verkleinert nur die Maße. */
internal val barHeight: Dp
    @Composable get() = if (Impala.appearance.compact) 40.dp else 44.dp

/** Schwebende Fläche über der Karte (`--menu-bg`, `--shadow-pop`). */
@Composable
internal fun Floating(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val c = Impala.colors
    Surface(modifier, shape = RoundedCornerShape(Radius.lg), color = c.menu, contentColor = c.text, border = BorderStroke(1.dp, c.edgeSoft), shadowElevation = 8.dp, content = content)
}

@Composable
internal fun IconKey(icon: Int, label: String, size: Dp = barHeight, onClick: () -> Unit) =
    Box(Modifier.size(size).clip(CircleShape).clickable(onClickLabel = label, role = Role.Button, onClick = onClick), Alignment.Center) {
        Icon(painterResource(icon), label, Modifier.size(16.dp), tint = Impala.colors.text2)
    }

/** Name der Ansicht und Umschalter Themen | Seiten. */
@Composable
internal fun TitleBar(vm: GraphViewModel, modifier: Modifier = Modifier) = Floating(modifier) {
    val c = Impala.colors
    Row(Modifier.height(barHeight + 8.dp).padding(start = Space.s4, end = Space.s1), Arrangement.spacedBy(Space.s3, Alignment.Start), Alignment.CenterVertically) {
        Text("Wissensgraph", Modifier.weight(1f, fill = false), fontSize = TextSize.md, fontWeight = FontWeight.SemiBold, maxLines = 1)
        Row(Modifier.clip(RoundedCornerShape(Radius.md)).background(c.surface).padding(3.dp)) {
            GraphView.entries.forEach { v ->
                val on = v == vm.view
                Box(
                    Modifier.height(barHeight - 6.dp).clip(RoundedCornerShape(Radius.sm)).background(if (on) c.surfaceActive else Color.Transparent)
                        .clickable(role = Role.Tab) { vm.show(v) }.semantics { selected = on }.padding(horizontal = Space.s3),
                    Alignment.Center,
                ) { Text(v.label, color = if (on) c.text else c.text2, fontSize = TextSize.sm, fontWeight = FontWeight.Medium) }
            }
        }
    }
}

/** Suche und „Neu analysieren“. */
@Composable
internal fun Tools(vm: GraphViewModel, hasMap: Boolean, modifier: Modifier = Modifier, onFirst: () -> Unit) = Floating(modifier) {
    val c = Impala.colors
    Row(Modifier.height(barHeight + 8.dp).padding(horizontal = Space.s1), verticalAlignment = Alignment.CenterVertically) {
        Icon(painterResource(R.drawable.ic_i_search), null, Modifier.padding(horizontal = Space.s2).size(16.dp), tint = c.text2)
        BasicTextField(
            vm.query, { vm.query = it; vm.searching = true },
            Modifier.weight(1f).onFocusChanged { if (it.isFocused) vm.searching = true },
            singleLine = true, textStyle = TextStyle(color = c.text, fontSize = TextSize.base), cursorBrush = SolidColor(c.accent),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search), keyboardActions = KeyboardActions { onFirst() },
            decorationBox = { field ->
                Box(contentAlignment = Alignment.CenterStart) {
                    if (vm.query.isEmpty()) Text("Auf der Karte suchen", color = c.text2, fontSize = TextSize.base, maxLines = 1)
                    field()
                }
            },
        )
        if (vm.view == GraphView.TOPICS && hasMap) IconKey(R.drawable.ic_i_sync, "Neu analysieren") { vm.analyse() }
    }
}

@Composable
internal fun StatusBar(s: GraphStatus, vm: GraphViewModel, modifier: Modifier = Modifier) = Floating(modifier) {
    val c = Impala.colors
    Row(Modifier.padding(start = Space.s4, end = Space.s1).heightIn(min = 44.dp), Arrangement.spacedBy(Space.s2), Alignment.CenterVertically) {
        if (s.busy) CircularProgressIndicator(Modifier.size(14.dp), strokeWidth = 2.dp)
        Column(Modifier.weight(1f, fill = false).widthIn(max = 420.dp).padding(vertical = Space.s1_5)) {
            Text(s.title, fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold)
            if (s.text.isNotEmpty()) Text(s.text, color = c.text2, fontSize = TextSize.sm)
        }
        s.action?.let { TextButton(vm::analyse) { Text(it, fontSize = TextSize.sm) } }
        if (s.busy) Spacer(Modifier.width(Space.s2)) else IconKey(R.drawable.ic_i_x, "Meldung schließen") { vm.dismissStatus() }
    }
}

private val TopicLegend = listOf(
    GraphKind.FRAGILE to "Auffrischen", GraphKind.BUILDING to "Im Aufbau", GraphKind.MASTERED to "Gelernt",
    GraphKind.DISCOVER to "Neu", GraphKind.GAP to "Lücke",
)
private val PageLegend = listOf(GraphKind.NOTE to "Notizen", GraphKind.HEFT to "Hefte")

/** Legende; Antippen hebt einen Lernstand auf der Karte hervor. */
@Composable
internal fun Legend(map: GraphMap, vm: GraphViewModel, vertical: Boolean, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val counts = map.nodes.groupingBy { it.kind }.eachCount()
    val entries: @Composable (Modifier) -> Unit = { item ->
        (if (vm.view == GraphView.TOPICS) TopicLegend else PageLegend).forEach { (kind, label) ->
            val n = counts[kind] ?: return@forEach
            val on = vm.filter == kind
            Row(
                item.height(barHeight).clip(RoundedCornerShape(Radius.sm)).background(if (on) c.tint2 else Color.Transparent)
                    .clickable(role = Role.Checkbox) { vm.filter = if (on) null else kind }.semantics { selected = on }.padding(horizontal = 10.dp),
                Arrangement.spacedBy(Space.s2), Alignment.CenterVertically,
            ) {
                KindMark(kind)
                Text(label, if (vertical) Modifier.weight(1f) else Modifier, fontSize = TextSize.sm, maxLines = 1)
                Text("$n", color = c.text2, fontSize = TextSize.xs)
            }
        }
    }
    Floating(modifier) {
        if (vertical) Column(Modifier.padding(Space.s1).width(160.dp)) { entries(Modifier.fillMaxWidth()) }
        else Row(Modifier.horizontalScroll(rememberScrollState()).padding(Space.s1)) { entries(Modifier) }
    }
}

/** Nächster Lernschritt; die Stecknadel zeigt ihn auf der Karte. */
@Composable
internal fun NextStep(map: GraphMap, modifier: Modifier = Modifier, onPick: (String) -> Unit) {
    val next = map.next?.let { map.nodes[it.toInt()] } ?: return
    val c = Impala.colors
    Floating(modifier) {
        Row(
            Modifier.clickable { onPick(next.id) }.heightIn(min = 52.dp).padding(start = Space.s3, end = Space.s4, top = Space.s1_5, bottom = Space.s1_5),
            Arrangement.spacedBy(Space.s3), Alignment.CenterVertically,
        ) {
            Icon(painterResource(R.drawable.ic_i_pin), null, Modifier.size(18.dp), tint = c.accent)
            Column(Modifier.weight(1f, fill = false)) {
                Text("Als Nächstes", color = c.text2, fontSize = TextSize.xs)
                Text(next.title, fontSize = TextSize.base, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Text(if (next.due > 0u) "${next.due} fällig" else next.kind.label, color = c.due, fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold, maxLines = 1)
        }
    }
}

@Composable
internal fun ZoomButtons(state: GraphMapState, modifier: Modifier = Modifier) = Floating(modifier) {
    Column(Modifier.padding(Space.s1)) {
        IconKey(R.drawable.ic_i_plus, "Vergrößern") { state.zoom(1.5f) }
        IconKey(R.drawable.ic_i_minus, "Verkleinern") { state.zoom(1 / 1.5f) }
        IconKey(R.drawable.ic_i_expand, "Ganze Karte") { state.whole() }
    }
}

@Composable
internal fun EmptyMap(vm: GraphViewModel, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val topics = vm.view == GraphView.TOPICS
    Column(modifier.widthIn(max = 420.dp).padding(Space.s6), Arrangement.spacedBy(Space.s2), Alignment.CenterHorizontally) {
        Text(if (topics) "Baue deine Themenlandkarte" else "Noch keine Seiten", color = c.text, fontFamily = Literata, fontSize = 24.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)
        Text(
            if (topics) "Die KI ordnet deine Karteikarten in Fächer und Themen. Jedes Fach wird eine Insel, und was du lernst, färbt sich ein."
            else "Lege eine Notiz oder ein Heft an, dann erscheint die Seite hier.",
            color = c.text2, fontSize = TextSize.md, textAlign = TextAlign.Center,
        )
        if (topics) Button(vm::analyse, Modifier.padding(top = Space.s2)) { Text("Jetzt analysieren") }
    }
}

/** Ohne Eingabe das Verzeichnis der Inseln, sonst passende Regionen und Orte. */
private fun found(map: GraphMap, vm: GraphViewModel): Pair<List<Int>, List<Int>> {
    val q = vm.query.trim()
    val regions = map.regions.indices.filter { i -> map.regions[i].let { it.name.isNotEmpty() && if (q.isEmpty()) it.parent == null else it.name.contains(q, true) } }
    val nodes = if (q.isEmpty()) emptyList() else map.nodes.indices.filter { vm.matches(map.nodes[it]) }
    return regions.take(if (q.isEmpty()) 60 else 4) to nodes.take(12)
}

internal fun first(map: GraphMap?, vm: GraphViewModel): Picked? {
    val (regions, nodes) = found(map ?: return null, vm)
    return regions.firstOrNull()?.let { Picked(region = map.regions[it].id) } ?: nodes.firstOrNull()?.let { Picked(node = map.nodes[it].id) }
}

@Composable
internal fun SearchResults(map: GraphMap, vm: GraphViewModel, modifier: Modifier = Modifier, onPick: (Picked) -> Unit) = Floating(modifier) {
    val (regions, nodes) = found(map, vm)
    Column(Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState()).padding(Space.s1)) {
        regions.forEach { RegionRow(map.regions[it], vm.view, island = true, onPick) }
        nodes.forEach { NodeRow(map.nodes[it], onPick) }
        if (regions.isEmpty() && nodes.isEmpty()) Text("Nichts gefunden", Modifier.padding(Space.s3), color = Impala.colors.text2, fontSize = TextSize.sm)
    }
}
