package org.impala67.app.study

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LoadingIndicator
import androidx.compose.foundation.focusable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import org.impala67.app.core.ImpalaStore
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Literata
import org.impala67.app.ui.theme.Space
import uniffi.impala_ffi.CardInfo
import uniffi.impala_ffi.PracticeKind

/**
 * Lernmodus (web/anki-study.js): eine große ruhige Karte → „Antwort zeigen“ → vier Bewertungen mit den
 * Intervallen des Kerns. [deck] `null` lernt alle Stapel. [onExit] führt dorthin zurück, wo es begonnen hat.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ReviewScreen(store: ImpalaStore, deck: String?, onExit: () -> Unit, modifier: Modifier = Modifier, feynman: Boolean = false, practice: PracticeKind? = null) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val prefs = (context.applicationContext as org.impala67.app.ImpalaApp).prefs
    val record = prefs.telemetry.collectAsStateWithLifecycle(true)
    val vm = viewModel(key = "review:$deck:$feynman:$practice") { ReviewViewModel(store, deck, { record.value }, feynman, prefs, practice) }
    val state by vm.state.collectAsStateWithLifecycle()
    val error by vm.error.collectAsStateWithLifecycle()
    val hint by vm.hint.collectAsStateWithLifecycle()
    val explanation by vm.explanation.collectAsStateWithLifecycle()
    val checking by vm.checking.collectAsStateWithLifecycle()
    val verdict by vm.verdict.collectAsStateWithLifecycle()
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { vm.leftApp() }
    // funktion: lernen.hinweise
    LaunchedEffect(hint) {
        hint?.let { android.widget.Toast.makeText(context, it, android.widget.Toast.LENGTH_LONG).show(); vm.hint.value = null }
    }
    val haptics = LocalHapticFeedback.current
    var editing by remember { mutableStateOf(false) }
    var options by remember { mutableStateOf(false) }

    val s = state
    val focus = remember { FocusRequester() }
    LaunchedEffect(s?.card?.id, s?.showBack, editing, options) {
        if (!editing && !options && !(feynman && s?.showBack == false)) {
            runCatching { focus.requestFocus() }
        }
    }
    // funktion: lernen.selbsteinschaetzung
    // shortcuts.js (Anki-Zweig): Leertaste/Enter = Antwort zeigen, danach „Gut“, 1–4 = bewerten, Strg+Z = letzte Bewertung zurück.
    val keys = Modifier.focusRequester(focus).focusable().onPreviewKeyEvent { e ->
        if (e.type != KeyEventType.KeyDown || editing || options || s?.card == null) return@onPreviewKeyEvent false
        // Im Erklär-Feld lösen ␣ und 1–4 keine Lern-Kürzel aus (experimente.js).
        if (feynman && !s.showBack) return@onPreviewKeyEvent false
        val grade = when (e.key) { Key.One, Key.NumPad1 -> 1; Key.Two, Key.NumPad2 -> 2; Key.Three, Key.NumPad3 -> 3; Key.Four, Key.NumPad4 -> 4; else -> 0 }
        when {
            e.isCtrlPressed && e.key == Key.Z -> { if (s.canUndo) vm.undo(); true }
            !e.isCtrlPressed && (e.key == Key.Spacebar || e.key == Key.Enter || e.key == Key.NumPadEnter) -> {
                // Gehaltene Taste: Die Wiederholungen dürfen nicht Karte um Karte bewerten.
                if (e.nativeKeyEvent.repeatCount == 0) { if (s.showBack) vm.grade(3) else vm.reveal() }
                true
            }
            !e.isCtrlPressed && s.showBack && grade > 0 -> { vm.grade(grade); true }
            else -> false
        }
    }
    Column(modifier.fillMaxSize().background(Impala.colors.panel).then(keys)) {
        val card = s?.card
        ReviewHeader(
            deck, modeText(feynman, s), leech = card?.leech == true, left = if (card == null) null else s.remaining,
            canUndo = s?.canUndo == true, onExit = onExit, onUndo = vm::undo,
            onEdit = card?.let { { editing = true } }, onSuspend = card?.let { { vm.suspend() } }, onOptions = { options = true },
        )
        if (s == null) {
            Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) { LoadingIndicator() }
            return@Column
        }
        if (card == null) {
            Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                ReviewDone(s, onRecheck = { vm.refresh(unpin = true) }, onMore = vm::more, onRound = vm::startRound, onExit = onExit)
            }
        } else {
            StudySheet(
                store, card, s.showBack,
                Modifier.weight(1f).padding(horizontal = Space.s4, vertical = Space.s2)
                    .widthIn(max = 760.dp).fillMaxWidth().align(Alignment.CenterHorizontally),
            ) {
                if (feynman && !s.showBack) {
                    FeynmanInput(explanation, { LearningInput.typed(); vm.explanation.value = it }, checking, vm::check, vm::reveal)
                }
                if (s.showBack) verdict?.takeIf { it.cardId == card.id }?.let { FeynmanFeedback(it.result) }
            }
            Box(
                Modifier.padding(horizontal = Space.s4).padding(bottom = Space.s3).widthIn(max = 760.dp).fillMaxWidth()
                    .align(Alignment.CenterHorizontally),
            ) {
                if (s.showBack) {
                    GradeButtons(s.preview) { g ->
                        haptics.performHapticFeedback(if (g == 1) HapticFeedbackType.Reject else HapticFeedbackType.Confirm)
                        vm.grade(g)
                    }
                } else if (!feynman) {
                    RevealButton {
                        haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                        vm.reveal()
                    }
                }
            }
        }
        if (editing && card != null) CardEditorSheet(store, card.id, card.deck, onDismiss = { editing = false }, onSaved = { vm.refresh(showBack = s.showBack) })
        if (options) DeckConfigDialog(store, deck ?: card?.deck) { options = false; vm.refresh(showBack = s.showBack) }
    }
    error?.let { ErrorDialog(it, vm::dismissError) }
}

/** Lernart neben dem Stapelnamen (`study-mode`). */
private fun modeText(feynman: Boolean, s: ReviewState?): String? = when (s?.practice) {
    PracticeKind.LEARNED_TODAY -> "Heute gelernt (${s.roundSize})"
    PracticeKind.ALL -> "Alle Karten (${s.roundSize})"
    null -> if (feynman) "Mit eigenen Worten" else null
}

/** Die große Karte: Frage mittig; nach dem Aufdecken darunter die Antwort. Nur die Karte scrollt. */
@Composable
private fun StudySheet(store: ImpalaStore, card: CardInfo, showBack: Boolean, modifier: Modifier, extra: @Composable () -> Unit) {
    val c = Impala.colors
    BoxWithConstraints(modifier.clip(RoundedCornerShape(24.dp)).background(c.text.copy(alpha = 0.05f))) {
        val narrow = maxWidth < 560.dp
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).heightIn(min = maxHeight)
                .padding(horizontal = if (narrow) Space.s6 else 44.dp, vertical = if (narrow) 26.dp else 36.dp),
            verticalArrangement = Arrangement.spacedBy(Space.s6, if (showBack) Alignment.Top else Alignment.CenterVertically),
        ) {
            val front = if (narrow) 24.sp else 29.sp
            CardContent(card.front, store, style = TextStyle(fontFamily = Literata, fontSize = front, lineHeight = front * 1.35f))
            if (showBack) {
                HorizontalDivider(color = c.edgeSoft)
                CardContent(card.back, store, style = TextStyle(fontFamily = Literata, fontSize = if (narrow) 18.sp else 19.sp, lineHeight = 29.sp))
            }
            extra()
        }
    }
}
