package org.impala67.app.home

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import org.impala67.app.ui.theme.Impala
import uniffi.impala_ffi.StudySummary
import kotlin.math.PI
import kotlin.math.atan2
import kotlin.math.hypot

// Maße aus home-lernzeit.js: Ring von R0 bis R1 um die Mitte, Bild 320 × 296 bzw. 252 × 252 (Mini-Uhr).
private const val R0 = 50f
private const val R1 = 122f
private const val WIDTH = 320f
private const val HEIGHT = 296f
const val DIAL_RATIO = WIDTH / HEIGHT
private const val MINI = 252f

/** Mini-Uhr der zugeklappten Lernzeit-Karte (`.hv-mini-dial`). */
@Composable
fun MiniDial(sum: StudySummary, modifier: Modifier) {
    val track = Impala.colors.surfaceActive
    Canvas(modifier) { rays(sum, size.width / MINI, track, dim = { _, _ -> false }) }
}

/**
 * Tagesuhr (`.hv-dial`): 24 Strahlen = Stunden, Farben = Fächer. Tippen auf eine Stunde zeigt ihre Zeit
 * in der Mitte und blendet die übrigen ab; [subject] hebt ein Fach hervor.
 */
// funktion: lernen.tagesuhr
@Composable
fun StudyDial(sum: StudySummary, hour: Int?, subject: Int?, onHour: (Int?) -> Unit, modifier: Modifier) {
    val c = Impala.colors
    val measurer = rememberTextMeasurer()
    val selected by rememberUpdatedState(hour)
    val select by rememberUpdatedState(onHour)
    val tap = Modifier.pointerInput(Unit) {
        detectTapGestures { p ->
            val hit = hourAt(p, Offset(size.width / 2f, size.height / 2f), size.width / WIDTH)
            select(hit.takeIf { it != selected })
        }
    }
    Canvas(modifier.then(tap).semantics { contentDescription = sum.headline }) {
        val k = size.width / WIDTH
        rays(sum, k, c.surface) { h, s -> (hour != null && h != hour) || (subject != null && s != null && s != subject) }
        val label = TextStyle(color = c.text2, fontSize = (12 * k).toSp())
        for ((h, x, y) in HOUR_LABELS) centered(measurer, "$h Uhr", label, x * k, y * k)
        val value = HomeText.dur(if (hour != null) sum.hours[hour].minutes else sum.total)
        centered(measurer, value, TextStyle(color = c.text, fontSize = (21 * k).toSp(), fontWeight = FontWeight.SemiBold), 0f, 3 * k)
        centered(measurer, if (hour != null) "$hour bis ${hour + 1} Uhr" else "gelernt", label, 0f, 20 * k)
    }
}

private val HOUR_LABELS = listOf(Triple(0, 0f, -132f), Triple(6, 143f, 4f), Triple(12, 0f, 142f), Triple(18, -143f, 4f))

/** Stunde unter dem Finger; außerhalb des Rings `null`. */
private fun hourAt(p: Offset, center: Offset, k: Float): Int? {
    val d = p - center
    if (hypot(d.x, d.y) / k !in R0 - 6..R1 + 14) return null
    val turn = (atan2(d.y, d.x) + PI / 2) / (2 * PI)
    return (((turn + 1) % 1) * 24).toInt().coerceIn(0, 23)
}

private fun DrawScope.rays(sum: StudySummary, k: Float, track: Color, dim: (hour: Int, subject: Int?) -> Boolean) {
    sum.hours.forEachIndexed { h, hour ->
        drawPath(wedge(R0 * k, R1 * k, h), track, alpha = if (dim(h, null)) 0.22f else 1f)
        for (p in hour.parts) {
            val s = p.subject.toInt()
            val color = sum.subjects.getOrNull(s)?.let { fachColor(it.color) } ?: continue
            val r = { x: Double -> (R0 + x.toFloat() * (R1 - R0)) * k }
            drawPath(wedge(r(p.inner), r(p.outer), h), color, alpha = if (dim(h, s)) 0.22f else 1f)
        }
    }
}

/** Ringstück einer Stunde mit etwas Luft zu den Nachbarn; 0 Uhr steht oben. */
private fun DrawScope.wedge(r0: Float, r1: Float, hour: Int): Path {
    val start = (hour + 0.09f) * 15f - 90f
    val sweep = 0.82f * 15f
    return Path().apply {
        arcTo(Rect(center, r1), start, sweep, forceMoveTo = true)
        arcTo(Rect(center, r0), start + sweep, -sweep, forceMoveTo = false)
        close()
    }
}

/** Text waagerecht zentriert; [y] ist die Grundlinie, beides ab der Mitte (wie `text-anchor: middle` im SVG). */
private fun DrawScope.centered(measurer: TextMeasurer, text: String, style: TextStyle, x: Float, y: Float) {
    val t = measurer.measure(text, style, softWrap = false, maxLines = 1)
    drawText(t, topLeft = Offset(center.x + x - t.size.width / 2f, center.y + y - t.firstBaseline))
}
