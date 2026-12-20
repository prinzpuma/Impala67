package org.impala67.app.heft

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke as DrawStroke
import uniffi.impala_ffi.HeftPageData
import uniffi.impala_ffi.HeftShape
import uniffi.impala_ffi.HeftShapeGrip
import uniffi.impala_ffi.HeftShapeItem
import uniffi.impala_ffi.HeftSpot
import uniffi.impala_ffi.HeftStroke
import uniffi.impala_ffi.heftDragShape
import uniffi.impala_ffi.heftShapeAt
import uniffi.impala_ffi.heftShapeHandles
import uniffi.impala_ffi.heftShapeOutline
import kotlin.math.abs

// funktion: heft.form-bearbeiten
// Gezeichnete Formen nachträglich bearbeiten (PWA: heft-shape.js). Treffer, Griffe, Ziehen und Drehen
// rechnet der Kern (core/impala-heft/src/shape_edit.rs), hier nur Weiterleiten und Zeichnen.

/** Oberste Form, deren Linie der Punkt trifft; [unit]: Seiteneinheiten je dp. */
fun shapeAt(pg: HeftPageData, x: Double, y: Double, unit: Double): HeftStroke? {
    val strokes = pg.strokes.filter { it.shape != null }
    if (strokes.isEmpty()) return null
    val items = strokes.mapNotNull { s -> s.shape?.let { HeftShapeItem(it, s.size) } }
    return heftShapeAt(items, x, y, unit)?.let { strokes.getOrNull(it.toInt()) }
}

/** Punkte `[x, y, druck, …]` einer Form: ihr Umriss mit vollem Druck. */
fun shapePoints(shape: HeftShape): List<Float> {
    val o = heftShapeOutline(shape)
    val out = ArrayList<Float>(o.size / 2 * 3)
    for (j in 0 until o.size / 2) { out += o[j * 2]; out += o[j * 2 + 1]; out += 1f }
    return out
}

/** Gleiche Form bis auf Rundung beim Speichern. */
fun HeftShape.sameAs(other: HeftShape?): Boolean {
    if (this == other) return true
    if (other == null || other.javaClass != javaClass) return false
    val a = heftShapeOutline(this)
    val b = heftShapeOutline(other)
    return a.size == b.size && a.indices.all { abs(a[it] - b[it]) < 0.01f }
}

/** Geste an der ausgewählten Form; gerechnet wird immer von der Form bei Gestenbeginn aus. */
class ShapeDrag(val orig: HeftShape, private val grip: HeftShapeGrip, private val from: HeftSpot) {
    fun to(x: Double, y: Double, unit: Double, pageH: Double): HeftShape =
        heftDragShape(orig, grip, from, HeftSpot(x, y), unit, pageH)
}

private val SelBlue = Color(0xFF2F6FED)
private const val HANDLE_RADIUS = 6f

/** Griffe der ausgewählten Form: [k] Pixel je Seiteneinheit, [unit] Seiteneinheiten je dp (bleibt beim Zoomen gleich groß). */
fun DrawScope.drawShapeHandles(shape: HeftShape, k: Float, unit: Float, pageH: Float) {
    val h = heftShapeHandles(shape, unit.toDouble(), pageH.toDouble()) ?: return
    fun at(p: HeftSpot) = Offset(p.x.toFloat() * k, p.y.toFloat() * k)
    val px = unit * k
    val r = HANDLE_RADIUS * px
    if (h.frame.isNotEmpty()) {
        val path = Path()
        h.frame.forEachIndexed { i, p -> at(p).let { if (i == 0) path.moveTo(it.x, it.y) else path.lineTo(it.x, it.y) } }
        drawPath(path, SelBlue, style = DrawStroke(1.5f * px, pathEffect = PathEffect.dashPathEffect(floatArrayOf(6f * px, 4f * px))))
    }
    val rotate = h.rotate?.let(::at)
    val stem = h.stem?.let(::at)
    if (rotate != null && stem != null) drawLine(SelBlue, stem, rotate, 1.5f * px)
    for (p in h.points) {
        drawCircle(SelBlue, r, at(p))
        drawCircle(Color.White, r, at(p), style = DrawStroke(2f * px))
    }
    if (rotate != null) {
        drawCircle(Color.White, r, rotate)
        drawCircle(SelBlue, r, rotate, style = DrawStroke(2f * px))
    }
}
