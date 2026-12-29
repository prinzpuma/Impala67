package org.impala67.app.study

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
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.impala67.app.core.ImpalaStore
import org.impala67.app.settings.DevicePrefs
import org.impala67.app.ui.shell.ChatRoute
import org.impala67.app.ui.shell.PageRoute
import org.impala67.app.ui.shell.ReviewRoute
import uniffi.impala_ffi.ClockStep
import uniffi.impala_ffi.LearnContext
import uniffi.impala_ffi.LearningClock
import uniffi.impala_ffi.LearningSessionInput
import uniffi.impala_ffi.PageKind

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
 * Lernzeit-Erfassung: meldet dem Kern ([LearningClock]), was sichtbar ist, jede Eingabe und einen Takt. Leerlauf,
 * Pausen, neue Sitzungen und die 40-Minuten-Erinnerung regelt der Kern, gleich für alle Versionen.
 */
class LearningTracker(private val store: ImpalaStore) {
    private val clock = LearningClock()
    private val saving = Mutex()

    /** Leerlauf mit Tier (nicht in Notizen) und seine Pose, jede Pause eine andere. */
    var animal by mutableStateOf(false)
        private set
    var pose by mutableStateOf(IdlePose.entries.random())
        private set

    // funktion: lernen.pausen-erinnerung
    /** Die Erinnerung nach 40 Minuten am Stück ist offen. */
    var breakAsk by mutableStateOf(false)

    fun show(ctx: LearnContext?) = apply(clock.show(System.currentTimeMillis(), ctx))
    fun poke() = apply(clock.poke(System.currentTimeMillis()))
    fun tick(reminders: Boolean) = apply(clock.tick(System.currentTimeMillis(), reminders))

    /** „5 Min Pause“: pausieren bis zur nächsten Eingabe, danach zählt der Lernblock von vorn. */
    fun rest() = apply(clock.rest(System.currentTimeMillis()))

    private fun apply(step: ClockStep) {
        step.save?.let(::save)
        if (step.animal && !animal) pose = IdlePose.entries[(pose.ordinal + 1) % IdlePose.entries.size]
        animal = step.animal
        if (step.remind) breakAsk = true
    }

    /**
     * Speichert in der Reichweite der App: Ein Seitenwechsel bricht den aufrufenden Effekt ab, der Abschnitt ginge
     * sonst verloren oder die alte Ansicht überschriebe die neue. Der Reihe nach, damit der längere Stand gewinnt.
     */
    private fun save(input: LearningSessionInput) {
        store.scope.launch { saving.withLock { runCatching { store.write { it.saveLearningSession(input) } } } }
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
    var showAnimal by remember { mutableStateOf(false) }
    var ctx by remember { mutableStateOf<LearnContext?>(null) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle) {
        val obs = LifecycleEventObserver { _, e ->
            // Direkt pausieren, nicht über einen Zustand: Compose zeichnet ab ON_STOP nicht mehr neu, der Abschnitt
            // liefe sonst weiter und die Nacht mit gesperrtem Bildschirm zählte als Lernzeit.
            if (e == Lifecycle.Event.ON_STOP) tracker.show(null)
            if (e == Lifecycle.Event.ON_START) { showAnimal = false; resumes++ }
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
    LaunchedEffect(tracker) { LearningInput.events.collect { tracker.poke() } }
    val active = record && !paused
    LaunchedEffect(ctx, active, resumes) { tracker.show(if (active) ctx else null) }
    // Takt alle 5 s: Leerlauf und fällige Pause erkennen.
    LaunchedEffect(ctx, active, breakOn) {
        while (active && ctx != null) {
            delay(5_000)
            tracker.tick(breakOn)
        }
    }
    // Die Lernzeit läuft mit der ersten Eingabe sofort weiter; das Tier bleibt noch kurz sichtbar und geht dann
    // (sonst ist es beim ersten Touch weg, bevor man es wahrnimmt). Wie lernzeit.js `ANIMAL_LINGER_MS`.
    LaunchedEffect(tracker.animal) {
        if (tracker.animal) showAnimal = true else if (showAnimal) { delay(ANIMAL_LINGER_MS); showAnimal = false }
    }
    Box(
        Modifier.fillMaxSize()
            .pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) {
                        awaitPointerEvent(PointerEventPass.Initial)
                        tracker.poke()
                    }
                }
            }
            .onPreviewKeyEvent { tracker.poke(); false },
    ) {
        content()
        IdleAnimal(showAnimal && ctx != null && ctx?.category != "notes", tracker.pose, Modifier.align(Alignment.BottomEnd))
    }
    if (tracker.breakAsk) {
        val keepLearning: () -> Unit = { tracker.breakAsk = false; tracker.poke() }
        AlertDialog(
            onDismissRequest = keepLearning,
            title = { Text("Zeit für eine kurze Pause?") },
            text = { Text("Du lernst schon 40 Minuten am Stück. Eine 5-minütige Pause hilft deinem Gehirn, das Gelernte zu festigen.") },
            confirmButton = { TextButton({ tracker.breakAsk = false; tracker.rest() }) { Text("5 Min Pause") } },
            dismissButton = { TextButton(keepLearning) { Text("Weiterlernen") } },
        )
    }
}
