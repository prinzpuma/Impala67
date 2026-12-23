package org.impala67.app.heft

import androidx.ink.rendering.android.canvas.CanvasStrokeRenderer
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PointMode
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke as DrawStroke
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.nativeCanvas
import androidx.ink.strokes.Stroke

/** Papierfarbe der Seiten (heft.js `paintPaper`); bleibt auch im dunklen Modus hell. */
val PaperColor = Color(0xFFFBFAF7)

/** Raster aller Papiere in Seiteneinheiten. */
private const val GAP = 28f

private data class PaperKey(val paper: Paper, val height: Int)
private val paperCache = java.util.concurrent.ConcurrentHashMap<PaperKey, List<Offset>>()

/**
 * Arbeitsobjekte je Thread: Export und Heftbild für die KI zeichnen im Hintergrund, während die Ansicht im
 * Hauptthread zeichnet. Geteilt überschriebe einer dem anderen die Matrix (Striche falsch skaliert).
 */
private class InkScratch {
    val canvas = android.graphics.Matrix()
    val lod = android.graphics.Matrix()
    val renderer = CanvasStrokeRenderer.create()
}
private val inkScratch = object : ThreadLocal<InkScratch>() {
    override fun initialValue() = InkScratch()
}

private fun paperPoints(paper: Paper, pageH: Float): List<Offset> {
    val key = PaperKey(paper, pageH.toInt())
    paperCache[key]?.let { return it }
    if (paperCache.size >= 32) paperCache.clear()
    val w = HeftPage.WIDTH
    val h = pageH
    val pts = ArrayList<Offset>()
    when (paper) {
        Paper.DOTS -> {
            var y = 40f
            while (y < h) {
                var x = 40f
                while (x < w) { pts += Offset(x, y); x += GAP }
                y += GAP
            }
        }
        else -> {
            val lined = paper == Paper.LINED
            var y = if (lined) 96f else GAP
            while (y < (if (lined) h - 40f else h)) {
                pts += Offset(if (lined) 90f else 0f, y)
                pts += Offset(if (lined) w - 50f else w, y)
                y += GAP
            }
            if (paper == Paper.GRID) {
                var x = GAP
                while (x < w) { pts += Offset(x, 0f); pts += Offset(x, h); x += GAP }
            }
        }
    }
    paperCache[key] = pts
    return pts
}

/**
 * Papier einer Seite wie `paintPaper` in heft.js: Linien, Raster und Punkte in der Akzentfarbe,
 * gezeichnet in Seitenkoordinaten (Breite 1000, Höhe [pageH]), skaliert mit [k] (Pixel je Seiteneinheit).
 * Punkte und Linien werden je Papierart und Höhe zwischengespeichert (0 Allokationen pro Frame).
 */
fun DrawScope.drawPaper(paper: Paper, ink: Color, k: Float, pageH: Float = HeftPage.HEIGHT) {
    drawRect(PaperColor)
    if (paper == Paper.BLANK) return
    val pts = paperPoints(paper, pageH)
    withTransform({ scale(k, k, Offset.Zero) }) {
        when (paper) {
            Paper.DOTS -> drawPoints(pts, PointMode.Points, ink.copy(alpha = 0.35f), strokeWidth = 2.4f, cap = StrokeCap.Round)
            else -> {
                drawPoints(pts, PointMode.Lines, ink.copy(alpha = 0.22f), strokeWidth = 1f)
                if (paper == Paper.LINED) drawLine(ink.copy(alpha = 0.4f), Offset(90f, 40f), Offset(90f, pageH - 40f), strokeWidth = 1f)
            }
        }
    }
}

/**
 * ink-Striche in Seitenkoordinaten auf die Zeichenfläche (mit [k] Pixel je Seiteneinheit). [lod]: Pixel je
 * Seiteneinheit auf dem Bildschirm, falls die Fläche danach noch skaliert wird (Kamera-Zoom).
 */
fun DrawScope.drawInkStrokes(strokes: List<Stroke>, k: Float, lod: Float = k) {
    if (strokes.isEmpty()) return
    val scratch = inkScratch.get()!!
    scratch.canvas.setScale(k, k)
    scratch.lod.setScale(lod, lod)
    drawIntoCanvas { canvas ->
        // Der Renderer nutzt die Matrix nur für die Detailstufe; zeichnen muss der Canvas selbst skaliert.
        val native = canvas.nativeCanvas
        val saved = native.save()
        native.concat(scratch.canvas)
        for (stroke in strokes) scratch.renderer.draw(native, stroke, scratch.lod)
        native.restoreToCount(saved)
    }
}

/** Vorschau einer erkannten Form: Umriss `[x, y, …]` in Seiteneinheiten. */
class ShapePreview(val outline: List<Float>, val color: Color, val size: Double)

/** Formvorschau beim Halten (wie der fertige Strich `shape`: volle Deckkraft, runde Enden). */
fun DrawScope.drawShapePreview(shape: ShapePreview, k: Float) {
    val o = shape.outline
    if (o.size < 4) return
    val path = Path().apply {
        moveTo(o[0] * k, o[1] * k)
        for (j in 1 until o.size / 2) lineTo(o[j * 2] * k, o[j * 2 + 1] * k)
    }
    drawPath(path, shape.color, style = DrawStroke(width = (shape.size * 1.1 * 0.7).toFloat() * k, cap = StrokeCap.Round, join = StrokeJoin.Round))
}
