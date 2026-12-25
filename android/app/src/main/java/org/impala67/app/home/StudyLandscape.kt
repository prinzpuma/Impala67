package org.impala67.app.home

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.home.StudyTime.Companion.LAST
import org.impala67.app.ui.components.EaseOut
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.LocalAppearance
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.StudyLandDay
import kotlin.math.roundToInt

private const val EDGE = 0.035f
private val Hills = 130.dp
private val Axis = 28.dp

/** Waagerechte Lage eines Tages als Anteil der Breite. */
private fun xOf(day: Int) = EDGE + day * (1 - 2 * EDGE) / LAST

/**
 * 8-Wochen-Landschaft (`.hv-land`): ein Hügel je Tag, der gewählte Zeitraum in Akzentfarbe, das Impala
 * steht auf dem letzten gewählten Tag. Tippen wählt einen Tag, Wischen läuft über die Tage ([onPoint]).
 */
@Composable
fun StudyLandscape(land: List<StudyLandDay>, from: Int, to: Int, pointed: Int?, onPoint: (Int?) -> Unit, onChoose: (Int) -> Unit) {
    if (land.size != StudyTime.DAYS) return
    val c = Impala.colors
    val measurer = rememberTextMeasurer()
    val still = LocalAppearance.current.reduceMotion
    val at = pointed ?: to
    val animalX by animateFloatAsState(xOf(at), if (still) snap() else tween(280, easing = EaseOut), label = "tierX")
    val animalY by animateFloatAsState(land[at].height.toFloat() / 100f, if (still) snap() else tween(280, easing = EaseOut), label = "tierY")
    val point by rememberUpdatedState(onPoint)
    val choose by rememberUpdatedState(onChoose)
    val gestures = Modifier
        .pointerInput(Unit) { detectTapGestures { choose(dayAt(it.x, size.width)) } }
        .pointerInput(Unit) {
            var day = LAST
            detectHorizontalDragGestures(
                onDragStart = { day = dayAt(it.x, size.width); point(day) },
                onDragEnd = { point(null); choose(day) },
                onDragCancel = { point(null) },
            ) { change, _ -> day = dayAt(change.position.x, size.width); point(day) }
        }
    val step = { by: Int -> choose((to + if (from == to) by else 0).coerceIn(0, LAST)); true }
    val access = Modifier.semantics {
        contentDescription = "Letzte 8 Wochen. ${land[to].name}"
        customActions = listOf(
            CustomAccessibilityAction("Vorheriger Tag") { step(-1) },
            CustomAccessibilityAction("Nächster Tag") { step(1) },
        )
    }
    BoxWithConstraints(Modifier.fillMaxWidth().height(Hills + Axis).then(gestures).then(access).clipToBounds()) {
        Image(
            painterResource(R.drawable.lz_tier), null,
            Modifier.align(Alignment.TopStart).size(40.dp, 36.dp)
                .offset(x = maxWidth * animalX - 20.dp, y = Hills * (1 - animalY) - 36.dp + 7.dp),
        )
        val chosen = c.accent.copy(alpha = 0.62f).compositeOver(c.panel)
        val path = remember { Path() }
        Canvas(Modifier.matchParentSize()) {
            val h = Hills.toPx()
            path.hills(land, size.width, h)
            drawPath(path, c.surfaceActive)
            val half = (xOf(1) - xOf(0)) / 2
            val left = if (from == 0) 0f else xOf(from) - half
            val right = if (to == LAST) 1f else xOf(to) + half
            clipRect(left * size.width, 0f, right * size.width, h) {
                // Deckend (über der Kartenfläche gemischt), sonst schiene der graue Hügel durch.
                drawPath(path, chosen)
            }
            drawRect(c.surfaceActive, Offset(0f, h), Size(size.width, size.height - h))
            land.forEachIndexed { i, day ->
                if (day.tick.isEmpty()) return@forEachIndexed
                val now = i == LAST
                val style = TextStyle(color = if (now) c.text else c.text2, fontSize = TextSize.xs3, fontWeight = if (now) FontWeight.SemiBold else FontWeight.Normal)
                val t = measurer.measure(day.tick, style, softWrap = false, maxLines = 1)
                drawText(t, topLeft = Offset(xOf(i) * size.width - t.size.width / 2f, h + (size.height - h - t.size.height) / 2f))
            }
        }
    }
}

private fun dayAt(x: Float, width: Int) = ((x / width.coerceAtLeast(1) - EDGE) / (1 - 2 * EDGE) * LAST).roundToInt().coerceIn(0, LAST)

/** Weiche Kurve durch alle Tageshöhen, unten geschlossen. */
private fun Path.hills(land: List<StudyLandDay>, w: Float, h: Float) {
    val y = { i: Int -> h * (1 - land[i].height.toFloat() / 100f) }
    reset()
    moveTo(0f, y(0))
    lineTo(xOf(0) * w, y(0))
    for (i in 1..LAST) {
        val mid = (xOf(i - 1) + xOf(i)) / 2 * w
        cubicTo(mid, y(i - 1), mid, y(i), xOf(i) * w, y(i))
    }
    lineTo(w, y(LAST))
    lineTo(w, h)
    lineTo(0f, h)
    close()
}
