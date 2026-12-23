package org.impala67.app.study

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import org.impala67.app.study.stats.LearnData
import org.impala67.app.study.stats.SCard
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.LocalAppearance
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.DeckEntry
import uniffi.impala_ffi.ImpalaCore
import kotlin.math.abs
import kotlin.math.ln1p
import kotlin.math.max
import kotlin.math.min

private const val HINT = "Jeder Strich ist eine Karte. Je länger, desto fester sitzt sie. Farbig ist heute dran."
private const val INTRO_MS = 1100
private const val GROW_MS = 400f

/** Alle aktiven Karten mit Lernstand und die IDs, die heute dran sind (beides aus dem Kern). */
data class DiagramData(val cards: List<SCard>, val due: Set<String>)

fun loadDiagram(core: ImpalaCore) = DiagramData(
    LearnData.parse(core.learningStatsJson()).cards,
    core.studyQueue(null, utcOffsetMinutes(), false).dueNow.map { it.id }.toSet(),
)

/** 0,08 = neu … 1 = sitzt etwa drei Monate (`firmness` in anki-diagram.js). */
private fun firmness(c: SCard): Float =
    if (c.state == "new") 0.08f else min(1.0, 0.2 + 0.8 * ln1p(c.stability) / ln1p(90.0)).toFloat()

/** Zuletzt gezeigte Festigkeit: nach dem Lernen wächst der Strich von dort weiter. */
private val known = HashMap<String, Float>()

/** Ein Strich: Zielfestigkeit, Ausgangsfestigkeit (`null`: erster Aufbau) und ob er gewachsen ist. */
private data class Bar(val card: SCard, val to: Float, val from: Float?, val changed: Boolean)

private data class Group(val label: String, val bars: List<Bar>)

/**
 * Diagramm der Startseite (web/anki-diagram.js): jede Karte ein senkrecht zentrierter Strich, länger = sitzt
 * fester, Akzentfarbe = heute dran. Je Hauptstapel eine Gruppe (feste in der Mitte) mit Name darunter.
 * Bewegt wird nur, bis alle Striche ihre Länge haben. Antippen meldet die nächstliegende Karte.
 */
@Composable
fun CardDiagram(data: DiagramData, tops: List<DeckEntry>, onOpen: (SCard) -> Unit, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val still = LocalAppearance.current.reduceMotion
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val intro = remember { known.isEmpty() }
    val groups = remember(data, tops) {
        val byTop = data.cards.groupBy { it.deck.substringBefore(DECK_SEP) }
        tops.map { d ->
            // Feste Karten in die Mitte, neue an den Rand
            val row = ArrayDeque<Bar>()
            byTop[d.name].orEmpty().sortedByDescending(::firmness).forEachIndexed { i, card ->
                val f = firmness(card)
                val before = known[card.id]
                val bar = Bar(card, f, before, before != null && abs(before - f) > 0.005f)
                if (i % 2 == 1) row.addFirst(bar) else row.addLast(bar)
            }
            Group(d.label, row.toList())
        }
    }
    val time = remember { Animatable(0f) }
    LaunchedEffect(groups, still) {
        groups.forEach { g -> g.bars.forEach { known[it.card.id] = it.to } }
        if (still) time.snapTo(INTRO_MS.toFloat()) else {
            time.snapTo(0f)
            time.animateTo(INTRO_MS.toFloat(), tween(INTRO_MS, easing = LinearEasing))
        }
    }
    val total = data.cards.size
    BoxWithConstraints(
        modifier.fillMaxWidth().height(if (LocalAppearance.current.compact) 108.dp else 140.dp)
            .semantics { contentDescription = HINT },
    ) {
        val w = with(density) { maxWidth.toPx() }
        val h = with(density) { maxHeight.toPx() }
        val labelH = with(density) { 22.dp.toPx() }
        val gap = if (groups.size > 1) min(with(density) { 26.dp.toPx() }, w * 0.3f / (groups.size - 1)) else 0f
        val cell = min(with(density) { 20.dp.toPx() }, (w - gap * (groups.size - 1)) / max(1, total))
        val width = max(with(density) { 1.dp.toPx() }, min(with(density) { 5.dp.toPx() }, cell * 0.5f))
        val pad = with(density) { 8.dp.toPx() }
        fun length(f: Float) = max(width, (f - 0.08f) / 0.92f * (h - labelH - pad))
        val start = (w - cell * total - gap * (groups.size - 1)) / 2
        val places = buildList {
            var x = start
            for (g in groups) {
                for (b in g.bars) { add(b to x + cell / 2); x += cell }
                x += gap
            }
        }
        Canvas(
            Modifier.fillMaxSize().pointerInput(places) {
                detectTapGestures { at ->
                    places.minByOrNull { abs(it.second - at.x) }
                        ?.takeIf { abs(it.second - at.x) < 16.dp.toPx() }
                        ?.let { onOpen(it.first.card) }
                }
            },
        ) {
            val mid = (h - labelH) / 2
            for ((b, x) in places) {
                val wait = when {
                    intro -> abs(x - w / 2) / w * 700f
                    b.changed -> 250f + (b.card.id.hashCode().mod(350))
                    else -> 0f
                }
                val p = ((time.value - wait) / GROW_MS).coerceIn(0f, 1f)
                val eased = 1f - (1f - p) * (1f - p) * (1f - p)
                val from = if (intro) 0f else length(b.from ?: b.to)
                val len = from + (length(b.to) - from) * eased
                val alpha = if (intro) eased else 1f
                val lit = b.card.id in data.due || b.changed
                val half = max(0f, len - width) / 2
                drawLine(
                    color = if (lit) c.accent else c.text,
                    start = Offset(x, mid - half), end = Offset(x, mid + half + 0.5f),
                    strokeWidth = width, cap = StrokeCap.Round, alpha = alpha * (if (lit) 1f else 0.32f),
                )
            }
            var x = start
            val style = TextStyle(fontSize = TextSize.xs, fontWeight = FontWeight.Medium, color = c.text.copy(alpha = 0.7f))
            for (g in groups) {
                val span = cell * g.bars.size
                val room = (span + gap - 6.dp.toPx()).toInt()
                if (room > 16.dp.toPx()) {
                    val text = measurer.measure(g.label, style, TextOverflow.Ellipsis, maxLines = 1, constraints = Constraints(maxWidth = room))
                    drawText(text, topLeft = Offset(x + (span - text.size.width) / 2, h - text.size.height))
                }
                x += span + gap
            }
        }
    }
}
