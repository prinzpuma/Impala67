package org.impala67.app.home

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.heft.Segmented
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.LocalAppearance
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.StudySubject
import uniffi.impala_ffi.StudySummary
import uniffi.impala_ffi.studySummary

private val Ranges = listOf(1 to "Heute", 7 to "7 Tage", StudyTime.MONTH to "4 Wochen")

/** Zugeklappte Lernzeit-Karte (home-lernzeit.js): Mini-Uhr, heutige Zeit, Wochenziel und die stärksten Fächer. */
@Composable
fun StudyTimeTeaser(t: StudyTime, pageWidth: Dp, narrow: Boolean, rowHeight: Dp, onOpen: () -> Unit, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val small = pageWidth <= 560.dp
    val gap = (pageWidth * 0.024f).coerceIn(16.dp, 28.dp)
    Row(
        modifier.clip(RoundedCornerShape(Radius.xl)).background(c.text.copy(alpha = 0.06f)).clickable(onClickLabel = "Aufklappen", onClick = onOpen)
            .heightIn(min = if (narrow) 0.dp else rowHeight).padding(horizontal = 26.dp, vertical = if (LocalAppearance.current.compact) Space.s3 else Space.s5),
        horizontalArrangement = Arrangement.spacedBy(gap), verticalAlignment = Alignment.CenterVertically,
    ) {
        MiniDial(t.month, Modifier.size(if (small) 96.dp else minOf(rowHeight - 56.dp, pageWidth * 0.15f)))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Small("Lernzeit")
            Text(
                HomeText.dur(t.todayMin) + " heute", color = c.text, fontWeight = FontWeight.SemiBold,
                fontSize = (pageWidth.value * 0.022f).coerceIn(20f, 28f).sp, letterSpacing = (-0.2).sp,
            )
            WeekText(t)
            GoalBar(t, Modifier.padding(top = 5.dp))
            Text("Aufklappen", Modifier.padding(top = Space.s3), fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold, color = c.accent)
        }
        val top = t.month.subjects.take(4)
        if (!small && top.isNotEmpty()) {
            Box(Modifier.width(1.dp).height(100.dp).background(c.edgeSoft))
            Column(Modifier.weight(1.25f), verticalArrangement = Arrangement.spacedBy(7.dp)) {
                Small("Letzte 4 Wochen")
                top.forEach { s ->
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Swatch(s.color)
                        Text(s.name, Modifier.weight(1f), fontSize = TextSize.sm, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Small(HomeText.dur(s.minutes))
                    }
                }
            }
        }
    }
}

/** Aufgeklappte Lernzeit-Karte: Zeitraum, Tagesuhr mit Auswertung und die 8-Wochen-Landschaft. */
@Composable
fun StudyTimeCard(t: StudyTime, narrow: Boolean, onClose: () -> Unit, onGoal: () -> Unit, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val shape = RoundedCornerShape(Radius.xl)
    var from by rememberSaveable { mutableIntStateOf(StudyTime.DAYS - StudyTime.MONTH) }
    var to by rememberSaveable { mutableIntStateOf(StudyTime.LAST) }
    val sum = remember(t.days, t.streak, from, to) { studySummary(t.days, from.toUInt(), to.toUInt(), t.streak.toUInt()) }
    var pointed by remember { mutableStateOf<Int?>(null) }
    Column(modifier.fillMaxWidth().clip(shape).background(c.panel).border(1.dp, c.edgeSoft, shape)) {
        Head(t, narrow, onClose)
        Column(Modifier.padding(horizontal = 26.dp).padding(top = Space.s4)) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                Box(Modifier.weight(1f, fill = false).widthIn(max = 280.dp)) {
                    val chosen = Ranges.firstOrNull { to == StudyTime.LAST && to - from + 1 == it.first }
                    Segmented<Pair<Int, String>?>(Ranges, chosen, { it?.second.orEmpty() }) {
                        from = StudyTime.DAYS - (it?.first ?: 1)
                        to = StudyTime.LAST
                    }
                }
                TextLink("Ziel ändern", onGoal)
            }
            Detail(sum, narrow)
            Text(
                pointed?.let { t.land.getOrNull(it) }?.let { "${it.name}: " + if (it.minutes >= 1) HomeText.dur(it.minutes) else "nichts gelernt" } ?: sum.hint,
                Modifier.padding(top = Space.s5), fontSize = TextSize.xs, lineHeight = 20.sp, color = c.text2,
            )
        }
        StudyLandscape(t.land, from, to, pointed, onPoint = { pointed = it }) { from = it; to = it }
    }
}

@Composable
private fun Head(t: StudyTime, narrow: Boolean, onClose: () -> Unit) {
    val goal: @Composable (Modifier) -> Unit = { m ->
        Column(m, verticalArrangement = Arrangement.spacedBy(5.dp)) { WeekText(t); GoalBar(t) }
    }
    Column(Modifier.clickable(onClickLabel = "Einklappen", onClick = onClose).padding(start = 26.dp, end = 26.dp, top = 22.dp)) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(24.dp), Alignment.CenterVertically) {
            Text("Lernzeit", Modifier.weight(1f), fontSize = 22.sp, fontWeight = FontWeight.SemiBold, color = Impala.colors.text)
            if (!narrow) goal(Modifier.width(220.dp))
            Text("Einklappen", fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold, color = Impala.colors.accent)
        }
        if (narrow) goal(Modifier.fillMaxWidth().padding(top = Space.s2))
    }
}

/** Uhr und daneben (schmal: darunter) die Auswertung. Berühren hebt eine Stunde oder ein Fach hervor. */
@Composable
private fun Detail(sum: StudySummary, narrow: Boolean) {
    var hour by remember(sum) { mutableStateOf<Int?>(null) }
    var subject by remember(sum) { mutableStateOf<Int?>(null) }
    val dial: @Composable (Modifier) -> Unit = { m ->
        StudyDial(sum, hour, subject, { hour = it; subject = null }, m.aspectRatio(DIAL_RATIO))
    }
    val info: @Composable (Modifier) -> Unit = { m ->
        Info(sum, subject, { hour = null; subject = it.takeIf { s -> s != subject } }, m)
    }
    if (narrow) {
        Column(Modifier.fillMaxWidth().padding(top = 18.dp), Arrangement.spacedBy(Space.s4), Alignment.CenterHorizontally) {
            dial(Modifier.widthIn(max = 320.dp).fillMaxWidth())
            info(Modifier.fillMaxWidth())
        }
    } else {
        Row(Modifier.fillMaxWidth().padding(top = 18.dp), Arrangement.spacedBy(44.dp), Alignment.CenterVertically) {
            dial(Modifier.width(340.dp))
            info(Modifier.weight(1f))
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Info(sum: StudySummary, subject: Int?, onSubject: (Int) -> Unit, modifier: Modifier) {
    val c = Impala.colors
    Column(modifier) {
        Text(sum.headline, fontSize = 21.sp, lineHeight = 27.sp, fontWeight = FontWeight.Medium, color = c.text)
        Text(
            "Jeder Strahl ist eine Stunde des Tages. Je länger er ist, desto mehr hast du in dieser Stunde gelernt.",
            Modifier.widthIn(max = 380.dp).padding(top = Space.s1_5, bottom = Space.s4), fontSize = TextSize.xs, lineHeight = 18.sp, color = c.text2,
        )
        val longest = sum.subjects.firstOrNull()?.minutes?.coerceAtLeast(1.0) ?: 1.0
        sum.subjects.take(5).forEachIndexed { i, s ->
            SubjectRow(s, (s.minutes / longest).toFloat(), dim = subject != null && subject != i) { onSubject(i) }
        }
        FlowRow(Modifier.padding(top = 14.dp), Arrangement.spacedBy(22.dp), Arrangement.spacedBy(Space.s1)) {
            sum.facts.forEach { f ->
                Text(
                    buildAnnotatedString {
                        withStyle(SpanStyle(color = c.text, fontWeight = FontWeight.Bold)) { append(f.value) }
                        append(" " + f.text)
                    },
                    fontSize = TextSize.xs, color = c.text2,
                )
            }
        }
    }
}

@Composable
private fun SubjectRow(s: StudySubject, share: Float, dim: Boolean, onClick: () -> Unit) {
    val c = Impala.colors
    Row(
        Modifier.fillMaxWidth().heightIn(min = 32.dp).clip(RoundedCornerShape(Radius.xs)).clickable(onClick = onClick),
        horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Swatch(s.color)
        Text(s.name, Modifier.width(112.dp), fontSize = TextSize.sm, color = if (dim) c.text2 else c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Box(Modifier.weight(1f)) {
            Box(Modifier.fillMaxWidth(share.coerceIn(0.01f, 1f)).height(6.dp).clip(CircleShape).background(fachColor(s.color).copy(alpha = if (dim) 0.22f else 1f)))
        }
        Text(HomeText.dur(s.minutes), Modifier.width(76.dp), fontSize = TextSize.sm, color = c.text2, textAlign = TextAlign.End, maxLines = 1)
    }
}

@Composable
private fun WeekText(t: StudyTime) = Text(
    if (t.goalPct >= 100) "Wochenziel geschafft: ${HomeText.dur(t.weekMin)}"
    else "Diese Woche ${HomeText.dur(t.weekMin)} von ${HomeText.dur(t.goalMin.toDouble())}",
    fontSize = TextSize.xs, color = Impala.colors.text2,
)

/** `.hv-goalbar` */
@Composable
private fun GoalBar(t: StudyTime, modifier: Modifier = Modifier) {
    val c = Impala.colors
    Box(modifier.fillMaxWidth().height(5.dp).clip(CircleShape).background(c.surfaceActive)) {
        Box(Modifier.fillMaxWidth(t.goalPct / 100f).fillMaxHeight().background(if (t.goalPct > 0) c.accent else Color.Transparent, CircleShape))
    }
}

/** `.text-link`: unterstrichener Textknopf mit Touch-Höhe. */
@Composable
internal fun TextLink(text: String, onClick: () -> Unit, modifier: Modifier = Modifier) = Text(
    text, modifier.clip(CircleShape).clickable(onClick = onClick).padding(horizontal = Space.s2, vertical = Space.s3),
    fontSize = TextSize.sm, color = Impala.colors.text2, textDecoration = TextDecoration.Underline,
)
