package org.impala67.app.graph

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.rememberTextMeasurer
import org.impala67.app.ui.theme.FachColors
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.ImpalaColors
import uniffi.impala_ffi.GraphKind
import uniffi.impala_ffi.GraphLinkKind
import uniffi.impala_ffi.GraphMap
import uniffi.impala_ffi.GraphNode
import kotlin.math.max
import kotlin.math.min

/** Auf der Karte hervorgehoben: gewählter Ort oder Region, sonst die Treffer von Legende und Suche. */
internal class MapFocus(val node: Int? = null, val region: Int? = null, val match: ((GraphNode) -> Boolean)? = null)

/** Gelb und Rot der PWA gemischt (`--map-due`). */
internal val ImpalaColors.due: Color
    get() = Color(0.55f * warn.red + 0.45f * danger.red, 0.55f * warn.green + 0.45f * danger.green, 0.55f * warn.blue + 0.45f * danger.blue)
internal val ImpalaColors.gap: Color get() = if (isDark) Color(0xFF9A6DD7) else Color(0xFF8A67AB)

/** Farbe des Lernstands; Seiten tragen die Farbe ihres Fachs. */
internal fun ImpalaColors.tone(kind: GraphKind): Color = when (kind) {
    GraphKind.MASTERED -> success
    GraphKind.BUILDING -> accent
    GraphKind.FRAGILE -> due
    GraphKind.GAP -> gap
    else -> text2
}

internal fun fade(z: Float, from: Float) = ((z - from + 0.06f) / 0.1f).coerceIn(0f, 1f)

/**
 * Zeichnet die Landkarte: Inseln, Gebiete, Orte und Wege kommen fertig angeordnet aus dem Kern
 * (core/impala-karte). Vorlage ist web/graph-map.js, das iPad zeichnet dieselbe Karte mit denselben Maßen.
 */
// funktion: shell.wissensgraph
@Composable
internal fun GraphCanvas(state: GraphMapState, focus: MapFocus, onTap: (MapHit) -> Unit, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val density = LocalDensity.current.density
    val tap by rememberUpdatedState(onTap)
    val measurer = rememberTextMeasurer(cacheSize = 0)
    val fontScale = LocalDensity.current.fontScale
    val labels = remember(state.map, density, fontScale) { MapLabels(measurer, density) }
    Canvas(
        modifier.fillMaxSize()
            .onSizeChanged { state.resize(Size(it.width / density, it.height / density)) }
            .semantics { contentDescription = "Landkarte; einzelne Orte erreichst du über die Suche" }
            .pointerInput(state) { with(state) { gestures { tap(it) } } },
    ) {
        drawRect(c.bg0)
        val map = state.map ?: return@Canvas
        withTransform({ scale(density, density, Offset.Zero) }) { MapPainter(this, state, map, focus, c, labels).paint() }
    }
}

/** Ein Bild der Karte; gezeichnet wird in dp. */
internal class MapPainter(
    private val scope: DrawScope,
    private val state: GraphMapState,
    private val map: GraphMap,
    private val focus: MapFocus,
    private val c: ImpalaColors,
    private val labels: MapLabels,
) {
    private val camera = state.camera
    private val z = camera.z
    private val px = 1 / z
    private val w = scope.size.width / scope.density
    private val h = scope.size.height / scope.density

    private fun visible(x: Float, y: Float, r: Float): Boolean {
        val at = state.toScreen(x, y)
        val m = r * z
        return at.x > -m && at.y > -m && at.x < w + m && at.y < h + m
    }

    /** Wie deutlich ein Ort erscheint: Auswahl und Nachbarn, sonst die gewählte Region bzw. der Filter. */
    private fun strength(i: Int): Float {
        val node = map.nodes[i]
        val region = focus.region
        return when {
            focus.node != null -> if (i == focus.node || i in state.near[focus.node]) 1f else 0.28f
            focus.match?.invoke(node) == false -> 0.16f
            region != null && node.area.toInt() != region && node.island.toInt() != region -> 0.35f
            else -> 1f
        }
    }

    fun paint() {
        val origin = state.toScreen(0f, 0f)
        scope.withTransform({ translate(origin.x, origin.y); scale(z, z, Offset.Zero) }) {
            regions()
            edges()
            map.nodes.forEachIndexed { i, n -> if (visible(n.x, n.y, 100f)) place(i, n) }
        }
        scope.names()
        val next = map.next?.takeIf { focus.node == null } ?: return
        val n = map.nodes[next.toInt()]
        scope.pin(state.toScreen(n.x, n.y - n.r - 4), z.coerceIn(0.6f, 1.15f), c.accent, c.panel, c.onAccent)
    }

    private fun DrawScope.regions() = map.regions.forEachIndexed { i, r ->
        val (x, y, rw, rh) = r.rect
        if (!visible(x + rw / 2, y + rh / 2, max(rw, rh) / 2 + 160)) return@forEachIndexed
        val fach = FachColors[r.color.toInt()]
        val shape = state.shapes[i]
        val chosen = i == focus.region
        if (r.parent == null) {
            shape.contours.forEachIndexed { n, line ->
                drawPath(line, fach, if (n < shape.contours.size / 2f) 0.34f else 0.16f, Stroke(px))
            }
            drawPath(shape.outline, c.panel)
            drawPath(shape.outline, fach, if (chosen) 1f else 0.6f, Stroke((if (chosen) 2.5f else 1.4f) * px))
        } else if (r.name.isNotEmpty()) {
            // Gelerntes Gebiet ist eingefärbt, unbekanntes bleibt ein weißer Fleck
            drawPath(shape.outline, fach, 0.05f + 0.3f * r.value)
            val dash = if (r.value == 0f) PathEffect.dashPathEffect(floatArrayOf(5 * px, 5 * px)) else null
            drawPath(shape.outline, fach, if (chosen) 1f else 0.4f, Stroke((if (chosen) 2.5f else 1f) * px, pathEffect = dash))
        }
    }

    private fun DrawScope.edges() = map.edges.forEach { e ->
        val a = e.a.toInt()
        val b = e.b.toInt()
        val own = focus.node != null && (a == focus.node || b == focus.node)
        val prereq = e.kind == GraphLinkKind.PREREQ
        if (!prereq && !own && (focus.node != null || map.edges.size > 1500 || z < AREAS_FROM)) return@forEach
        val from = Offset(e.path[0], e.path[1])
        val over = Offset(e.path[2], e.path[3])
        val to = Offset(e.path[4], e.path[5])
        val mid = (from + to) / 2f
        if (!visible(mid.x, mid.y, (to - from).getDistance() / 2 + 60)) return@forEach
        val alpha = if (own) 0.95f else (if (prereq) 0.42f else 0.2f) * min(strength(a), strength(b))
        val color = (if (own) c.accent else c.text2).let { it.copy(alpha = alpha * it.alpha) }
        val dash = when (e.kind) {
            GraphLinkKind.BRIDGE -> PathEffect.dashPathEffect(floatArrayOf(1f, 7f))
            GraphLinkKind.MENTION -> PathEffect.dashPathEffect(floatArrayOf(5f, 6f))
            GraphLinkKind.PREREQ -> null
        }
        curve(from, over, to, color, Stroke(max(if (own) 2.2f else 1.4f, 0.8f * px), cap = StrokeCap.Round, pathEffect = dash))
        if (e.kind != GraphLinkKind.BRIDGE && z >= AREAS_FROM) arrow(over, to, color)
    }

    private fun DrawScope.place(i: Int, n: GraphNode) {
        val at = Offset(n.x, n.y)
        val alpha = strength(i)
        val page = n.kind == GraphKind.NOTE || n.kind == GraphKind.HEFT
        val tone = if (page) FachColors[map.regions[n.island.toInt()].color.toInt()] else c.tone(n.kind)
        when {
            z < AREAS_FROM -> drawCircle(tone, max(n.r * 0.8f, 2.5f * px), at, alpha)
            page -> page(n, at, tone, alpha)
            else -> skill(n, at, tone, alpha)
        }
        val chosen = i == focus.node
        if (chosen) drawCircle(c.accent, n.r + 6, at, style = Stroke(max(2.5f, 2 * px)))
        val show = if (chosen) 1f else fade(z, PLACES_FROM)
        if (show > 0) with(labels) { placeName(i, n, chosen, px.coerceIn(1f, 1.35f), c.text, c.panel, alpha * show) }
    }

    /** Notiz als Punkt, Heft als Blatt. */
    private fun DrawScope.page(n: GraphNode, at: Offset, tone: Color, alpha: Float) {
        if (n.kind == GraphKind.HEFT) {
            val corner = CornerRadius(4f)
            val top = at - Offset(n.r * 0.8f, n.r)
            drawRoundRect(tone, top, Size(n.r * 1.6f, n.r * 2), corner, alpha = alpha)
            drawRoundRect(c.panel, top, Size(n.r * 1.6f, n.r * 2), corner, Stroke(2.5f), alpha)
        } else {
            drawCircle(tone, n.r, at, alpha)
            drawCircle(c.panel, n.r, at, alpha, Stroke(2.5f))
        }
    }

    /** Lernstand ohne Farbe lesbar: Ring = Erinnerung, Zahl = fällig, Haken = gelernt, gestrichelt = Lücke. */
    private fun DrawScope.skill(n: GraphNode, at: Offset, tone: Color, alpha: Float) {
        val r = n.r
        val done = n.kind == GraphKind.MASTERED
        drawCircle(if (done) tone else c.panel, r, at, alpha)
        when (n.kind) {
            GraphKind.GAP -> drawCircle(tone, r, at, alpha, Stroke(3.2f, cap = StrokeCap.Round, pathEffect = PathEffect.dashPathEffect(floatArrayOf(3f, 5.5f))))
            else -> drawCircle(tone, r, at, alpha * if (n.kind == GraphKind.DISCOVER) 0.55f else 0.25f, Stroke(3.2f))
        }
        if (n.kind == GraphKind.BUILDING || n.kind == GraphKind.FRAGILE) {
            drawArc(tone, -90f, 360 * n.value, false, at - Offset(r, r), Size(2 * r, 2 * r), alpha, Stroke(3.2f, cap = StrokeCap.Round))
        }
        if (done) {
            val check = Path().apply {
                moveTo(at.x - r * 0.38f, at.y + r * 0.02f)
                lineTo(at.x - r * 0.1f, at.y + r * 0.32f)
                lineTo(at.x + r * 0.42f, at.y - r * 0.3f)
            }
            drawPath(check, c.panel, alpha, Stroke(2.6f, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
        val sign = if (n.due > 0u) n.due.toString() else if (n.kind == GraphKind.GAP) "?" else return
        with(labels) { sign(sign, at, min(13f, r * if (sign.length > 2) 0.72f else 0.95f), tone, alpha) }
    }

    /** Namen stehen in fester Bildschirmgröße über Inseln und Gebieten. */
    private fun DrawScope.names() = map.regions.forEachIndexed { i, r ->
        val island = r.parent == null
        val show = if (island) 1f else fade(z, AREAS_FROM)
        val at = state.toScreen(r.label[0], r.label[1])
        if (r.name.isEmpty() || show == 0f || at.x < -300 || at.y < -60 || at.x > w + 300 || at.y > h + 60) return@forEachIndexed
        val region = focus.region
        val quiet = focus.node != null ||
            (region != null && region != i && r.parent?.toInt() != region && map.regions[region].parent?.toInt() != i)
        val size = if (island) 21 * (z / 0.36f).coerceIn(0.6f, 1f) else 13 * (z * 1.2f).coerceIn(0.85f, 1.25f)
        // Der Abstand der Inseln ist 180 Einheiten: So berühren sich zwei Namen nie
        val room = if (island) (r.rect[2] + 170) * z else r.rect[2] * z + 10
        with(labels) { name(i, r.name, island, at, size, room, c.text, c.bg0, show * if (quiet) 0.55f else 1f) }
    }
}
