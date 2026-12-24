package org.impala67.app.graph

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.sp
import org.impala67.app.ui.theme.Literata
import uniffi.impala_ffi.GraphNode
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.sin

/**
 * Beschriftungen der Karte: einmal in Grundgröße gemessen, beim Zeichnen nur skaliert, damit Schieben und
 * Zoomen nichts neu setzen. Die Karte ist auf feste Maße ausgelegt, deshalb ohne Schriftgröße des Systems.
 */
internal class MapLabels(private val measurer: TextMeasurer, private val density: Float) {
    private val places = HashMap<Pair<Int, Boolean>, TextLayoutResult>()
    private val names = HashMap<Pair<Int, Int>, TextLayoutResult>()
    private val signs = HashMap<String, TextLayoutResult>()

    private fun measure(text: String, style: TextStyle) =
        measurer.measure(text, style, softWrap = true, density = Density(density, 1f), skipCache = true)

    /** Gesetzter Text mit [k]-facher Grundgröße, oben links an [at]; [halo] trennt ihn vom Untergrund. */
    private fun DrawScope.put(text: TextLayoutResult, at: Offset, k: Float, color: Color, alpha: Float, halo: Color?, haloWidth: Float = 3.5f) =
        withTransform({ translate(at.x, at.y); scale(k / this@MapLabels.density, k / this@MapLabels.density, Offset.Zero) }) {
            if (halo != null) drawText(text, halo, alpha = alpha, drawStyle = Stroke(haloWidth * this@MapLabels.density / k, join = StrokeJoin.Round))
            // `Fill` ausdrücklich: Der gesetzte Text merkt sich sonst den Umriss von eben.
            drawText(text, color, alpha = alpha, drawStyle = Fill)
        }

    /** Name eines Orts unter seinem Kreis, in den Zeilen aus dem Kern. */
    fun DrawScope.placeName(i: Int, n: GraphNode, chosen: Boolean, k: Float, color: Color, halo: Color, alpha: Float) {
        val text = places.getOrPut(i to chosen) {
            val weight = FontWeight(if (chosen) 650 else 500)
            measure(n.lines.joinToString("\n"), TextStyle(fontSize = 12.5.sp, lineHeight = 15.25.sp, fontWeight = weight, textAlign = TextAlign.Center))
        }
        put(text, Offset(n.x - text.size.width * k / this@MapLabels.density / 2, n.y + n.r + 6), k, color, alpha, halo)
    }

    /** Zahl oder Fragezeichen im Kreis. */
    fun DrawScope.sign(sign: String, at: Offset, size: Float, color: Color, alpha: Float) {
        val text = signs.getOrPut(sign) { measure(sign, TextStyle(fontSize = 13.sp, fontWeight = FontWeight.Bold)) }
        val k = size / 13
        put(text, at - Offset(text.size.width.toFloat(), text.size.height.toFloat()) * (k / this@MapLabels.density / 2), k, color, alpha, null)
    }

    /** Name einer Insel (über [at]) oder eines Gebiets (mittig); passt er nicht in [room], wird er kleiner und dann gekürzt. */
    fun DrawScope.name(i: Int, name: String, island: Boolean, at: Offset, size: Float, room: Float, color: Color, sea: Color, alpha: Float) {
        val base = if (island) 21f else 13f
        fun layout(text: String) = measure(
            text,
            TextStyle(fontFamily = Literata, fontSize = base.sp, fontWeight = FontWeight.SemiBold, fontStyle = if (island) FontStyle.Normal else FontStyle.Italic),
        )
        val scale = this@MapLabels.density
        var text = names.getOrPut(i to 0) { layout(name) }
        var k = size / base
        val width = text.size.width * k / scale
        if (width > room) {
            k = max(size * room / width, if (island) 11f else 10.5f) / base
            // Gekürzte Fassungen je Länge merken: Beim Zoomen kommen dieselben immer wieder
            val fits = (name.length * room * scale / (text.size.width * k)).toInt()
            if (fits < name.length) text = names.getOrPut(i to max(fits, 4)) { layout(name.take(max(fits - 1, 3)).trimEnd() + "…") }
        }
        val left = at.x - text.size.width * k / scale / 2
        val high = text.size.height * k / scale
        put(text, Offset(left, if (island) at.y - 4 - high else at.y - high / 2), k, color, alpha, sea.takeIf { island }, 4f)
    }
}

internal fun DrawScope.curve(from: Offset, over: Offset, to: Offset, color: Color, style: Stroke) =
    drawPath(Path().apply { moveTo(from.x, from.y); quadraticTo(over.x, over.y, to.x, to.y) }, color, style = style)

internal fun DrawScope.arrow(from: Offset, tip: Offset, color: Color) {
    val a = atan2(tip.y - from.y, tip.x - from.x)
    drawPath(
        Path().apply {
            moveTo(tip.x, tip.y)
            lineTo(tip.x - 9 * cos(a - 0.45f), tip.y - 9 * sin(a - 0.45f))
            lineTo(tip.x - 9 * cos(a + 0.45f), tip.y - 9 * sin(a + 0.45f))
            close()
        },
        color,
    )
}

/** Stecknadel am nächsten Lernschritt, Spitze bei [at]. */
internal fun DrawScope.pin(at: Offset, k: Float, color: Color, edge: Color, dot: Color) {
    val (x, y) = at
    val path = Path().apply {
        moveTo(x, y)
        cubicTo(x - 4 * k, y - 8 * k, x - 10 * k, y - 12 * k, x - 10 * k, y - 19 * k)
        arcTo(Rect(Offset(x, y - 19 * k), 10 * k), 180f, 180f, false)
        cubicTo(x + 10 * k, y - 12 * k, x + 4 * k, y - 8 * k, x, y)
        close()
    }
    drawPath(path, edge, style = Stroke(2 * k, join = StrokeJoin.Round))
    drawPath(path, color)
    drawCircle(dot, 3.6f * k, Offset(x, y - 19 * k))
}
