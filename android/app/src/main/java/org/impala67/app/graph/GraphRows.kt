package org.impala67.app.graph

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.impala67.app.ui.theme.FachColors
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.GraphKind
import uniffi.impala_ffi.GraphNode
import uniffi.impala_ffi.GraphRegion
import kotlin.math.roundToInt

internal val GraphKind.label: String
    get() = when (this) {
        GraphKind.FRAGILE -> "Auffrischen"
        GraphKind.BUILDING -> "Im Aufbau"
        GraphKind.MASTERED -> "Gelernt"
        GraphKind.DISCOVER -> "Noch nicht gelernt"
        GraphKind.GAP -> "Lernlücke"
        GraphKind.NOTE -> "Notiz"
        GraphKind.HEFT -> "Heft"
    }

private val Rank = listOf(GraphKind.FRAGILE, GraphKind.DISCOVER, GraphKind.BUILDING, GraphKind.GAP, GraphKind.MASTERED)

/** Reihenfolge in Listen: was als Nächstes dran ist, steht oben. */
internal val byNeed = compareByDescending<GraphNode> { it.due }.thenBy { Rank.indexOf(it.kind) }

internal fun percent(value: Float) = "${(value * 100).roundToInt()}%"

/** Zeichen für den Lernstand, wie auf der Karte (`.graph-mark`). */
@Composable
internal fun KindMark(kind: GraphKind) {
    val c = Impala.colors
    Canvas(Modifier.size(14.dp)) {
        val tone = c.tone(kind)
        val line = 2.5.dp.toPx()
        val r = size.minDimension / 2 - line / 2
        when (kind) {
            GraphKind.MASTERED, GraphKind.NOTE -> drawCircle(tone)
            GraphKind.HEFT -> drawRoundRect(tone, Offset(size.width * 0.1f, 0f), Size(size.width * 0.8f, size.height), CornerRadius(3.dp.toPx()))
            GraphKind.GAP -> drawCircle(tone, r, style = Stroke(2.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 3.dp.toPx()))))
            GraphKind.DISCOVER -> drawCircle(tone, r, alpha = 0.55f, style = Stroke(line))
            GraphKind.FRAGILE -> { drawCircle(tone, r, style = Stroke(line)); drawCircle(tone, 2.5.dp.toPx()) }
            GraphKind.BUILDING -> {
                drawCircle(tone, r, alpha = 0.3f, style = Stroke(line))
                drawArc(tone, -90f, 180f, false, Offset(line / 2, line / 2), Size(2 * r, 2 * r), style = Stroke(line))
            }
        }
    }
}

@Composable
private fun GraphRow(onClick: () -> Unit, content: @Composable RowScope.() -> Unit) = Row(
    Modifier.fillMaxWidth().heightIn(min = barHeight).clip(RoundedCornerShape(Radius.sm)).clickable(onClick = onClick).padding(horizontal = Space.s2, vertical = Space.s1),
    Arrangement.spacedBy(Space.s2), Alignment.CenterVertically, content,
)

@Composable
private fun RowScope.RowText(title: String, note: String?) {
    Text(title, Modifier.weight(1f), fontSize = TextSize.sm, maxLines = 1, overflow = TextOverflow.Ellipsis)
    if (note != null) Text(note, color = Impala.colors.text2, fontSize = TextSize.xs)
}

@Composable
internal fun NodeRow(n: GraphNode, onPick: (Picked) -> Unit) = GraphRow({ onPick(Picked(node = n.id)) }) {
    KindMark(n.kind)
    RowText(n.title, if (n.due > 0u) "${n.due} fällig" else null)
}

/** Fach, Thema oder Ordner; mit [island] steht davor eine kleine Insel in der Fachfarbe. */
@Composable
internal fun RegionRow(r: GraphRegion, view: GraphView, island: Boolean, onPick: (Picked) -> Unit) = GraphRow({ onPick(Picked(region = r.id)) }) {
    if (island) Box(Modifier.size(14.dp, 10.dp).clip(RoundedCornerShape(50, 45, 55, 40)).background(FachColors[r.color.toInt()]))
    RowText(r.name, if (view == GraphView.TOPICS) percent(r.value) else r.count.toString())
}
