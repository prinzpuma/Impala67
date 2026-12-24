package org.impala67.app.graph

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.positionChanged
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import org.impala67.app.ui.components.EaseOut
import uniffi.impala_ffi.GraphMap
import uniffi.impala_ffi.GraphNode
import uniffi.impala_ffi.GraphRegion
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

internal const val MAX_ZOOM = 2.6f
/** Ab hier sind einzelne Orte beschriftet und antippbar, darunter Gebiete und Inseln. */
internal const val PLACES_FROM = 0.5f
internal const val AREAS_FROM = 0.27f
private const val TOUCH = 22f
private const val DOUBLE_TAP_MS = 300

/** Ausschnitt: Kartenpunkt in der Mitte und Zoom; bei Zoom 1 ist eine Karteneinheit ein dp. */
internal data class Camera(val x: Float, val y: Float, val z: Float)

/** Von der Bedienung verdeckte Ränder in dp. */
internal data class MapInsets(val left: Float, val top: Float, val right: Float, val bottom: Float)

/** Angetippter Ort, angetippte Region oder (beides `null`) freies Wasser. */
internal data class MapHit(val node: Int? = null, val region: Int? = null)

/** Ausschnitt und Gesten der Landkarte (web/graph-map.js). Alle Maße in dp, wie die Karte aus dem Kern. */
@Stable
internal class GraphMapState(private val scope: CoroutineScope, private val calm: Boolean) {
    var map by mutableStateOf<GraphMap?>(null)
        private set
    var camera by mutableStateOf(Camera(0f, 0f, 1f))
        private set
    var insets = MapInsets(24f, 76f, 24f, 84f)
    var shapes: List<RegionShape> = emptyList()
        private set
    /** Nachbarn je Ort, für die Hervorhebung der Auswahl. */
    var near: List<Set<Int>> = emptyList()
        private set
    private var size = Size.Zero
    private var flight: Job? = null

    /** Neue Karte; [keep] behält den Ausschnitt (gleiche Karte nach einer Änderung). */
    fun show(next: GraphMap?, keep: Boolean) {
        val same = keep && map != null && next != null
        shapes = next?.regions.orEmpty().map(::RegionShape)
        near = List(next?.nodes?.size ?: 0) { HashSet<Int>() }.also { sets ->
            next?.edges?.forEach { sets[it.a.toInt()] += it.b.toInt(); sets[it.b.toInt()] += it.a.toInt() }
        }
        map = next
        if (next != null && size != Size.Zero && !same) camera = wholeMap(next)
    }

    fun resize(next: Size) {
        if (next == size || next.width <= 0 || next.height <= 0) return
        val first = size == Size.Zero
        size = next
        val m = map
        if (first && m != null) camera = wholeMap(m)
    }

    fun whole() { map?.let { flyTo(wholeMap(it)) } }

    fun zoom(factor: Float) =
        zoomAt(Offset((size.width + insets.left - insets.right) / 2, (size.height + insets.top - insets.bottom) / 2), factor, animated = true)

    fun toRegion(i: Int) {
        val r = map?.regions?.getOrNull(i) ?: return
        val m = if (r.parent == null) 80f else 30f
        flyTo(limited(frame(r.rect[0] - m, r.rect[1] - m, r.rect[2] + 2 * m, r.rect[3] + 2 * m, 1.3f)))
    }

    fun toNode(i: Int) {
        val n = map?.nodes?.getOrNull(i) ?: return
        val z = max(camera.z, 0.95f)
        flyTo(limited(Camera(n.x + (insets.right - insets.left) / 2 / z, n.y + (insets.bottom - insets.top) / 2 / z, z)))
    }

    fun toScreen(x: Float, y: Float) = Offset((x - camera.x) * camera.z + size.width / 2, (y - camera.y) * camera.z + size.height / 2)

    private fun frame(x: Float, y: Float, w: Float, h: Float, most: Float = 1.15f): Camera {
        val vw = max(size.width - insets.left - insets.right, 120f)
        val vh = max(size.height - insets.top - insets.bottom, 120f)
        val z = min(min(vw / w, vh / h), most)
        return Camera(x + w / 2 + (insets.right - insets.left) / 2 / z, y + h / 2 + (insets.bottom - insets.top) / 2 / z, z)
    }

    /** Ganze Karte ohne den leeren Rand des Meers. */
    private fun wholeMap(m: GraphMap) = frame(80f, 70f, m.width - 160, m.height - 140)

    private fun limited(c: Camera): Camera {
        val m = map ?: return c
        return c.copy(x = c.x.coerceIn(0f, m.width), y = c.y.coerceIn(0f, m.height))
    }

    private fun flyTo(to: Camera) {
        flight?.cancel()
        if (calm) { camera = to; return }
        val from = camera
        flight = scope.launch {
            animate(0f, 1f, animationSpec = tween(420, easing = EaseOut)) { t, _ ->
                // Zoom gleichmäßig empfunden (logarithmisch), Mitte passend dazu
                val z = from.z * (to.z / from.z).pow(t)
                val k = if (abs(to.z - from.z) < 1e-3f) t else (1 / from.z - 1 / z) / (1 / from.z - 1 / to.z)
                camera = Camera(from.x + (to.x - from.x) * k, from.y + (to.y - from.y) * k, z)
            }
        }
    }

    private fun zoomAt(at: Offset, factor: Float, animated: Boolean = false) {
        val m = map ?: return
        val lowest = min(wholeMap(m).z * 0.7f, 0.5f)
        val (x, y, old) = camera
        val z = (old * factor).coerceIn(lowest, MAX_ZOOM)
        val dx = at.x - size.width / 2
        val dy = at.y - size.height / 2
        val to = limited(Camera(x + dx / old - dx / z, y + dy / old - dy / z, z))
        if (animated) flyTo(to) else { flight?.cancel(); camera = to }
    }

    private fun shift(by: Offset) {
        camera = limited(camera.copy(x = camera.x - by.x / camera.z, y = camera.y - by.y / camera.z))
    }

    private fun nodeAt(at: Offset): Int? {
        val m = map ?: return null
        if (camera.z < PLACES_FROM - 0.06f) return null
        fun distance(n: GraphNode) = toScreen(n.x, n.y).let { hypot(it.x - at.x, it.y - at.y) }
        return m.nodes.indices.filter { distance(m.nodes[it]) < max(m.nodes[it].r * camera.z + 6, TOUCH) }.minByOrNull { distance(m.nodes[it]) }
    }

    private fun regionAt(at: Offset): Int? {
        val m = map ?: return null
        val x = camera.x + (at.x - size.width / 2) / camera.z
        val y = camera.y + (at.y - size.height / 2) / camera.z
        return m.regions.indices.lastOrNull { i ->
            val r = m.regions[i]
            (r.parent == null || (camera.z >= AREAS_FROM && r.name.isNotEmpty())) && r.outline.any { inside(it, x, y) }
        }
    }

    /** Schieben, Zusammenziehen, Tippen (sofort) und Doppeltippen auf freie Fläche zum Vergrößern. */
    suspend fun PointerInputScope.gestures(onTap: (MapHit) -> Unit) = coroutineScope {
        launch { wheel() }
        var lastTap = 0L
        var lastAt = Offset.Zero
        awaitEachGesture {
            val down = awaitFirstDown()
            flight?.cancel()
            var moved = false
            var travel = Offset.Zero
            while (true) {
                val event = awaitPointerEvent()
                if (event.changes.any { it.isConsumed }) return@awaitEachGesture
                val zoom = event.calculateZoom()
                val pan = event.calculatePan()
                travel += pan
                if (event.changes.count { it.pressed } > 1 || travel.getDistance() > viewConfiguration.touchSlop) moved = true
                if (moved && (zoom != 1f || pan != Offset.Zero)) {
                    shift(pan / density)
                    if (zoom != 1f) zoomAt(event.calculateCentroid() / density, zoom)
                    event.changes.forEach { if (it.positionChanged()) it.consume() }
                }
                if (event.changes.none { it.pressed }) {
                    if (moved) return@awaitEachGesture
                    val up = event.changes.first()
                    up.consume()
                    val at = down.position / density
                    val node = nodeAt(at)
                    val twice = up.uptimeMillis - lastTap < DOUBLE_TAP_MS && (at - lastAt).getDistance() < 40
                    lastTap = if (twice) 0 else up.uptimeMillis
                    lastAt = at
                    when {
                        node != null -> onTap(MapHit(node = node))
                        twice -> zoomAt(at, 1.8f, animated = true)
                        else -> onTap(MapHit(region = regionAt(at)))
                    }
                    return@awaitEachGesture
                }
            }
        }
    }

    /** Mausrad und Trackpad am Tablet. */
    private suspend fun PointerInputScope.wheel() = awaitPointerEventScope {
        while (true) {
            val event = awaitPointerEvent()
            if (event.type != PointerEventType.Scroll) continue
            val change = event.changes.first()
            zoomAt(change.position / density, exp(-change.scrollDelta.y.coerceIn(-1.5f, 1.5f) * 0.2f))
            change.consume()
        }
    }
}

/** Umrisse einer Region als geglättete Pfade. */
internal class RegionShape(r: GraphRegion) {
    val outline = Path().apply { r.outline.forEach { smooth(it) } }
    val contours = r.contours.map { Path().apply { smooth(it) } }
}

/** Geschlossene Linie durch die Punkte, Ecken über die Kantenmitten geglättet. */
private fun Path.smooth(p: List<Float>) {
    val n = p.size
    if (n < 6) return
    moveTo((p[n - 2] + p[0]) / 2, (p[n - 1] + p[1]) / 2)
    for (i in 0 until n step 2) quadraticTo(p[i], p[i + 1], (p[i] + p[(i + 2) % n]) / 2, (p[i + 1] + p[(i + 3) % n]) / 2)
    close()
}

/** Liegt der Punkt im Vieleck? (Strahl nach rechts) */
private fun inside(p: List<Float>, x: Float, y: Float): Boolean {
    var hit = false
    var j = p.size - 2
    for (i in 0 until p.size step 2) {
        val yi = p[i + 1]
        val yj = p[j + 1]
        if ((yi > y) != (yj > y) && x < (p[j] - p[i]) * (y - yi) / (yj - yi) + p[i]) hit = !hit
        j = i
    }
    return hit
}
