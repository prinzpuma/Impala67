package org.impala67.app.study

import kotlinx.coroutines.Dispatchers
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation3.runtime.NavKey
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.launch
import org.impala67.app.core.ImpalaStore
import org.impala67.app.settings.DevicePrefs
import org.impala67.app.ui.shell.ChatRoute
import org.impala67.app.ui.shell.PageRoute
import org.impala67.app.ui.shell.ReviewRoute
import uniffi.impala_ffi.LearningSessionInput
import uniffi.impala_ffi.PageKind
import uniffi.impala_ffi.TimeSegment
import java.time.Instant
import java.util.UUID

/** Wo gerade gelernt wird (lernzeit.js `categoryNow`): Kategorie und Quelle (Seite, Stapel, Chat). */
data class LearnContext(val category: String, val sourceId: String?)

/**
 * Tippen auf der Bildschirmtastatur: Es erzeugt weder Zeiger- noch Tastenereignisse, langes Schreiben galt deshalb
 * als Leerlauf. Textfelder melden es hier, [LearningTimeHost] zählt es als Eingabe.
 */
object LearningInput {
    private val _events = MutableSharedFlow<Unit>(extraBufferCapacity = 1, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    val events: SharedFlow<Unit> = _events

    fun typed() { _events.tryEmit(Unit) }
}

/**
 * Lernzeit-Erfassung (lernzeit.js): Sitzungen aus aktiven Abschnitten, nur in Chat, Kartenlernen, Heft- und
 * Notizseiten. Nach 60 s ohne Eingabe (Notizen: 3 min) pausiert sie rückwirkend ab der letzten Eingabe und zeigt
 * (außer in Notizen) das Leerlauf-Tier; jede Eingabe setzt fort. Nach 15 min Pause beginnt
 * eine neue Sitzung. Gespeichert wird wie in der PWA über `learningSessionUpsert`.
 */
class LearningTracker(private val store: ImpalaStore) {
    private class Session(val id: String, val startedAt: String, val ctx: LearnContext) {
        val segments = ArrayList<Pair<String, String>>()
        var activeStart: Instant? = null
        var pausedAt = 0L
    }

    private var current: Session? = null
    var lastActivity = System.currentTimeMillis()
        private set
    /** Seit wann ohne Unterbrechung gelernt wird (für die Pausen-Erinnerung). */
    var continuousSince = 0L
        private set

    fun poke() { lastActivity = System.currentTimeMillis() }

    /** Abschnitt öffnen oder fortsetzen (`openSegment`). */
    suspend fun open(ctx: LearnContext?) {
        if (ctx == null) { pause(); return }
        val now = System.currentTimeMillis()
        val s = current
        if (s != null && s.ctx == ctx) {
            if (s.activeStart != null) return
            if (now - s.pausedAt <= SESSION_GAP_MS) { s.activeStart = Instant.now(); s.pausedAt = 0; if (continuousSince == 0L) continuousSince = now; return }
        }
        if (s != null) pause()
        current = Session(UUID.randomUUID().toString(), Instant.now().toString(), ctx).also { it.activeStart = Instant.now() }
        if (continuousSince == 0L) continuousSince = now
    }

    /**
     * Abschnitt schließen und die Sitzung speichern (`pauseSegment` + `persistCurrent`).
     * [atMs]: Ende des Abschnitts – beim Leerlauf rückwirkend die letzte Eingabe.
     */
    suspend fun pause(atMs: Long = System.currentTimeMillis()) {
        val s = current ?: return
        val start = s.activeStart ?: return
        val end = Instant.ofEpochMilli(atMs).coerceAtLeast(start)
        s.segments += start.toString() to end.toString()
        s.activeStart = null
        s.pausedAt = end.toEpochMilli()
        continuousSince = 0
        persist(s)
    }

    private suspend fun persist(s: Session) {
        val seconds = s.segments.sumOf { (a, b) -> (Instant.parse(b).toEpochMilli() - Instant.parse(a).toEpochMilli()).coerceAtLeast(0) } / 1000
        if (seconds < 1) return
        runCatching {
            store.write {
                it.saveLearningSession(
                    LearningSessionInput(
                        id = s.id, startedAt = s.startedAt, endedAt = s.segments.last().second,
                        durationSeconds = seconds.toULong(),
                        segments = s.segments.map { (a, b) -> TimeSegment(a, b) },
                        category = s.ctx.category, subject = null, subjectSource = null, sourceId = s.ctx.sourceId,
                    ),
                )
            }
        }
    }

    companion object {
        const val SESSION_GAP_MS = 15 * 60_000L
        const val IDLE_MS = 60_000L
        /** Notizen liest man oft länger ohne Eingabe. */
        const val NOTES_IDLE_MS = 3 * 60_000L
        const val BREAK_MS = 40 * 60_000L
    }
}

/**
 * Hülle um die ganze App: meldet Eingaben an den [LearningTracker], folgt dem aktuellen Ziel, pausiert im
 * Hintergrund und in den Einstellungen ([paused]) und zeigt das Leerlauf-Tier sowie die Pausen-Erinnerung.
 */
private const val ANIMAL_LINGER_MS = 2_500L

@Composable
fun LearningTimeHost(store: ImpalaStore, prefs: DevicePrefs, current: NavKey, paused: Boolean, content: @Composable () -> Unit) {
    val tracker = remember(store) { LearningTracker(store) }
    val record by prefs.telemetry.collectAsStateWithLifecycle(true)
    val breakOn by prefs.breakReminder.collectAsStateWithLifecycle(false)
    /** Zählt jede Rückkehr in den Vordergrund: Der Abschnitt öffnet dann neu (Schlüssel des Effekts unten). */
    var resumes by remember { mutableIntStateOf(0) }
    var idle by remember { mutableStateOf(false) }
    var showAnimal by remember { mutableStateOf(false) }
    var pose by remember { mutableStateOf(IdlePose.entries.random()) }
    var breakAsk by remember { mutableStateOf(false) }
    var ctx by remember { mutableStateOf<LearnContext?>(null) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle) {
        val obs = LifecycleEventObserver { _, e ->
            // Direkt pausieren, nicht über einen Zustand: Compose zeichnet ab ON_STOP nicht mehr neu, der Abschnitt
            // liefe sonst weiter und die Nacht mit gesperrtem Bildschirm zählte als Lernzeit.
            if (e == Lifecycle.Event.ON_STOP) store.scope.launch(Dispatchers.Main.immediate) { tracker.pause() }
            if (e == Lifecycle.Event.ON_START) { tracker.poke(); idle = false; showAnimal = false; resumes++ }
        }
        lifecycle.addObserver(obs)
        onDispose { lifecycle.removeObserver(obs) }
    }
    LaunchedEffect(current) {
        ctx = when (current) {
            is ReviewRoute -> LearnContext("cards", current.deck)
            is ChatRoute -> LearnContext("ai", current.id)
            is PageRoute -> {
                val kind = runCatching { store.write { it.page(current.id)?.summary?.kind } }.getOrNull()
                if (kind == null) null else LearnContext(if (kind == PageKind.HEFT) "notebook" else "notes", current.id)
            }
            else -> null
        }
    }
    LaunchedEffect(tracker) { LearningInput.events.collect { tracker.poke(); idle = false } }
    val active = record && !paused && !idle
    LaunchedEffect(ctx, active, resumes) { tracker.open(if (active) ctx else null) }
    // Takt alle 5 s: Leerlauf erkennen, Pausen-Erinnerung nach 40 Minuten am Stück.
    LaunchedEffect(ctx, active, breakOn) {
        while (active && ctx != null) {
            delay(5_000)
            val now = System.currentTimeMillis()
            val limit = if (ctx?.category == "notes") LearningTracker.NOTES_IDLE_MS else LearningTracker.IDLE_MS
            if (now - tracker.lastActivity > limit) {
                tracker.pause(tracker.lastActivity) // Leerlauf zählt nie als Lernzeit
                pose = IdlePose.entries[(pose.ordinal + 1) % IdlePose.entries.size] // jede Pause eine andere Pose
                idle = true
                showAnimal = true
            }
            if (breakOn && tracker.continuousSince > 0 && now - tracker.continuousSince > LearningTracker.BREAK_MS) breakAsk = true
        }
    }
    // Die Lernzeit läuft mit der ersten Eingabe sofort weiter; das Tier bleibt noch kurz sichtbar und geht dann
    // (sonst ist es beim ersten Touch weg, bevor man es wahrnimmt). Wie lernzeit.js `ANIMAL_LINGER_MS`.
    LaunchedEffect(idle) {
        if (!idle && showAnimal) { delay(ANIMAL_LINGER_MS); showAnimal = false }
    }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    Box(
        Modifier.fillMaxSize()
            .pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) {
                        awaitPointerEvent(PointerEventPass.Initial)
                        tracker.poke()
                        if (idle) idle = false
                    }
                }
            }
            .onPreviewKeyEvent { tracker.poke(); if (idle) idle = false; false },
    ) {
        content()
        IdleAnimal(showAnimal && ctx != null && ctx?.category != "notes", pose, Modifier.align(Alignment.BottomEnd))
    }
    if (breakAsk) {
        // Auch beim Wegtippen: Ohne neuen Beginn käme die Frage beim nächsten Takt (5 s) schon wieder.
        val keepLearning: () -> Unit = { breakAsk = false; scope.launch { tracker.pause(); tracker.open(ctx) } }
        AlertDialog(
            onDismissRequest = keepLearning,
            title = { Text("Zeit für eine kurze Pause?") },
            text = { Text("Du lernst schon 40 Minuten am Stück. Eine 5-minütige Pause hilft deinem Gehirn, das Gelernte zu festigen.") },
            confirmButton = { TextButton({ breakAsk = false; idle = true; scope.launch { tracker.pause() } }) { Text("5 Min Pause") } },
            dismissButton = { TextButton(keepLearning) { Text("Weiterlernen") } },
        )
    }
}
