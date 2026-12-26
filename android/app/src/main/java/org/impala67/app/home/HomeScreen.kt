package org.impala67.app.home

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.impala67.app.R
import org.impala67.app.ui.components.TintButton
import org.impala67.app.ui.components.TintLabel
import org.impala67.app.ui.components.riseIn
import org.impala67.app.ui.desk.AiButtonSpace
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.LocalAppearance
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.PageSummary

/** Was die Startseite auslöst; die Shell entscheidet, wohin es geht. */
data class HomeActions(
    val openPage: (String) -> Unit,
    val newPage: () -> Unit,
    val study: () -> Unit,
    val settings: () -> Unit,
    val conflicts: () -> Unit,
    val toast: (String) -> Unit,
    val heftThumbnail: HeftThumb = { _, _ -> },
    /** Einen Stapel lernen (Knopf „Fach lernen“ der Lernanalyse). */
    val studyDeck: ((String) -> Unit)? = null,
    /** Einstellungen → Sync („Sync einrichten“ im Backup-Hinweis). */
    val syncSettings: () -> Unit = settings,
)

/** Maße der Startseite (home.css): Die Seite füllt das Fenster, obere Reihe 60 %, untere 40 % der freien Höhe. */
private class HomeMetrics(width: Dp, val window: Dp, pins: Boolean, alert: Boolean) {
    /** Eine Spalte (Container-Query 700 px). */
    val narrow = width <= 700.dp
    private val free = window - 200.dp - (if (pins) 56.dp else 0.dp) - (if (alert) 56.dp else 0.dp)
    val top = minOf(free * 0.6f, width * 0.36f).coerceIn(208.dp, 480.dp)
    val low = (free * 0.4f).coerceIn(150.dp, 320.dp)
}

/**
 * Startseite (web/home-view.js + home.css): oben die Blätter-Mappe und die Karteikarten, darunter Lernzeit
 * und Tagesartikel, unten die Lernanalyse (lernanalyse.js).
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun HomeScreen(vm: HomeViewModel, actions: HomeActions, modifier: Modifier = Modifier) {
    val state by vm.state.collectAsStateWithLifecycle()
    val history by vm.history.collectAsStateWithLifecycle()
    val analysis by vm.analysis.collectAsStateWithLifecycle()
    var showHistory by rememberSaveable { mutableStateOf(false) }
    val s = state
    if (s == null) {
        Box(modifier.fillMaxSize(), contentAlignment = Alignment.Center) { LoadingIndicator() }
        return
    }
    val compact = LocalAppearance.current.compact
    BoxWithConstraints(modifier.fillMaxSize().background(Impala.colors.panel)) {
        val m = HomeMetrics(maxWidth, maxHeight, s.pins.isNotEmpty(), s.conflictCount > 0)
        val gap = if (compact) Space.s3 else Space.s4
        val pageWidth = minOf(maxWidth, 1400.dp)
        val itemMod = Modifier.widthIn(max = 1320.dp).fillMaxWidth()
        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                start = if (m.narrow) Space.s5 else if (compact) Space.s6 else 40.dp,
                end = if (m.narrow) Space.s5 else if (compact) Space.s6 else 40.dp,
                top = if (compact) Space.s4 else 26.dp,
                bottom = AiButtonSpace,
            ),
            verticalArrangement = Arrangement.spacedBy(gap),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            item(key = "top") { TopRow(s, compact, actions, itemMod.riseIn(0)) }
            if (s.conflictCount > 0) item(key = "conflict") { ConflictAlert(s.conflictCount, actions.conflicts, itemMod.riseIn(1)) }
            item(key = "backup") { BackupAlert(actions.syncSettings, actions.toast, itemMod.riseIn(1)) }
            item(key = "upper") { UpperRow(s, m, gap, actions, itemMod.riseIn(1)) }
            if (s.pins.isNotEmpty()) item(key = "pins") { Pins(s.pins, actions.openPage, itemMod.riseIn(2)) }
            item(key = "lower") { LowerRow(s, m, gap, pageWidth, actions, vm, { showHistory = true }, itemMod.riseIn(2)) }
            analysis?.let { a ->
                item(key = "analysis") {
                    HomeAnalysisCard(a, m.narrow, actions.study, actions.studyDeck ?: { actions.study() }, itemMod.riseIn(3))
                }
            }
        }
    }
    if (showHistory) ArticleHistorySheet(history.orEmpty(), actions.openPage) { showHistory = false }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun TopRow(s: HomeState, compact: Boolean, actions: HomeActions, modifier: Modifier) {
    Row(modifier.fillMaxWidth(), Arrangement.spacedBy(Space.s4), Alignment.CenterVertically) {
        Text(
            s.greeting + (if (s.name.isNotEmpty()) ", " + s.name else "") + ".", Modifier.weight(1f),
            color = Impala.colors.text, fontSize = if (compact) 22.sp else 26.sp, lineHeight = if (compact) 28.sp else 33.sp,
            fontWeight = FontWeight.SemiBold, letterSpacing = (-0.01).em,
        )
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s1)) {
            TintButton(actions.newPage) { TintLabel("+ Neue Seite") }
            IconButton(actions.settings, shapes = IconButtonDefaults.shapes()) {
                Icon(painterResource(R.drawable.ic_i_gear), "Startseite anpassen", Modifier.size(17.dp), tint = Impala.colors.text2)
            }
        }
    }
}

/** Mappe und Karteikarten, breit nebeneinander (1,55 : 1). */
@Composable
private fun UpperRow(s: HomeState, m: HomeMetrics, gap: Dp, actions: HomeActions, modifier: Modifier) {
    if (m.narrow) Column(modifier, verticalArrangement = Arrangement.spacedBy(gap)) {
        HomeTray(s.sheets, m.top, actions.openPage, actions.newPage, actions.heftThumbnail, Modifier.fillMaxWidth())
        HomeDeck(s, if (s.recall == null) 0.dp else 240.dp, m.window, actions.study, Modifier.fillMaxWidth())
    } else Row(modifier, horizontalArrangement = Arrangement.spacedBy(gap)) {
        HomeTray(s.sheets, m.top, actions.openPage, actions.newPage, actions.heftThumbnail, Modifier.weight(1.55f))
        HomeDeck(s, m.top, m.window, actions.study, Modifier.weight(1f))
    }
}

/** Lernzeit und Tagesartikel: nebeneinander, solange beide zugeklappt sind; aufgeklappt über die ganze Breite. */
@Composable
private fun LowerRow(
    s: HomeState, m: HomeMetrics, gap: Dp, pageWidth: Dp, actions: HomeActions, vm: HomeViewModel, onHistory: () -> Unit, modifier: Modifier,
) {
    var timeOpen by rememberSaveable { mutableStateOf(false) }
    var openArticle by rememberSaveable { mutableStateOf<String?>(null) }
    val article = s.article
    val articleOpen = article != null && !article.read && openArticle == article.article.id
    val time: @Composable (Modifier) -> Unit = { mod ->
        if (timeOpen) StudyTimeCard(
            s.time, m.narrow, onClose = { timeOpen = false },
            onGoal = { vm.cycleGoal { min -> actions.toast("Wochenziel: " + HomeText.dur(min.toDouble())) } }, mod,
        ) else StudyTimeTeaser(s.time, pageWidth, m.narrow, m.low, { timeOpen = true }, mod)
    }
    val teaser: @Composable (ArticleState, Modifier) -> Unit = { a, mod ->
        ArticleTeaser(a, if (m.narrow) 0.dp else m.low, m.window, { openArticle = a.article.id }, onHistory, mod)
    }
    if (article != null && !m.narrow && !timeOpen && !articleOpen) {
        Row(modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(gap)) {
            time(Modifier.weight(1.55f).fillMaxHeight())
            teaser(article, Modifier.weight(1f).fillMaxHeight())
        }
        return
    }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(gap)) {
        time(Modifier.fillMaxWidth())
        when {
            article == null -> {}
            articleOpen -> ArticleCard(
                article, { openArticle = null }, actions.openPage, { vm.markArticleRead(article.article.id) }, onHistory,
            )
            else -> teaser(article, Modifier.fillMaxWidth())
        }
    }
}

/** Angeheftete Seiten (`.hv-pins`): Chips mit gekürztem Titel. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Pins(pages: List<PageSummary>, onOpen: (String) -> Unit, modifier: Modifier) {
    FlowRow(modifier, horizontalArrangement = Arrangement.spacedBy(Space.s2), verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        pages.forEach { page ->
            TintButton({ onOpen(page.id) }, Modifier.widthIn(max = 220.dp), strong = false) { PageLabel(page, TextSize.sm, FontWeight.Medium) }
        }
    }
}

/** `.hv-alert`: nur bei echtem Handlungsbedarf. */
@Composable
private fun ConflictAlert(count: Int, onSolve: () -> Unit, modifier: Modifier) {
    val c = Impala.colors
    Row(
        modifier.fillMaxWidth().clip(CircleShape).background(c.alertBg).padding(start = Space.s4, end = Space.s1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            (if (count == 1) "Ein Sync-Konflikt wartet" else "$count Sync-Konflikte warten") + " auf deine Entscheidung.",
            fontSize = TextSize.sm, color = c.alertText, modifier = Modifier.weight(1f).padding(vertical = Space.s2),
        )
        TextButton(onSolve) { Text("Lösen", fontSize = TextSize.sm, color = c.alertText, textDecoration = TextDecoration.Underline) }
    }
}
