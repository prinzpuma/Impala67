package org.impala67.app.study

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import org.impala67.app.core.ImpalaStore
import org.impala67.app.settings.DevicePrefs
import uniffi.impala_ffi.CardInfo
import uniffi.impala_ffi.CoreException
import uniffi.impala_ffi.PracticeKind
import uniffi.impala_ffi.StudyQueue

/** Stand des Lernmodus. */
data class ReviewState(
    val queue: StudyQueue,
    val card: CardInfo?,
    /** Noch zu zeigende Karten: heute offen bzw. in der Runde. */
    val remaining: Int,
    /** Runde außer der Reihe (`null`: normales Lernen) und mit wie vielen Karten sie begann. */
    val practice: PracticeKind?,
    val roundSize: Int,
    /** Heute gelernt und nächster Termin, sobald keine Karte mehr liegt. */
    val learned: Int,
    val nextInDays: UInt?,
    val preview: List<String>,
    val showBack: Boolean,
    val canUndo: Boolean,
)

/**
 * Lernmodus (`ankiStudyHtml` in render-anki.js, Bewerten in app-click-anki.js). Planung und Intervalle
 * liefert der Kern: `studyQueue`, `reviewPreview`, `reviewCard`. Die Karte bleibt bis zur Bewertung
 * festgepinnt, auch wenn sich die Warteschlange ändert (kein Wechsel mitten im Nachdenken).
 */
class ReviewViewModel(
    private val store: ImpalaStore,
    private val deck: String?,
    private val telemetry: () -> Boolean = { true },
    /** Feynman-Lernmodus: erst erklären, die KI prüft ([check]) und schlägt eine Note vor. */
    val feynman: Boolean = false,
    private val prefs: DevicePrefs? = null,
    practice: PracticeKind? = null,
) : ViewModel() {
    private val _state = MutableStateFlow<ReviewState?>(null)
    val state: StateFlow<ReviewState?> = _state.asStateFlow()

    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    /** Kurzer Hinweis als Toast (Ehrlichkeit, Pause, KI-Fehler); der Bildschirm setzt ihn nach dem Zeigen zurück. */
    val hint = MutableStateFlow<String?>(null)

    /** Erklärung des Lernenden zur angezeigten Karte und das Ergebnis der Prüfung. */
    val explanation = MutableStateFlow("")
    val checking = MutableStateFlow(false)
    val verdict = MutableStateFlow<FeynmanVerdict?>(null)
    private val hints = StudyHints()

    private var pinned: String? = null
    /** Runde außer der Reihe (`S.ankiCustomQueue`): übrige Karten-IDs; `null` = noch nicht geladen. */
    private var practice: PracticeKind? = practice
    private var round: MutableList<String>? = null
    private var roundSize = 0
    private var busy = false
    /** Für die Lern-Telemetrie (telemetrie.js): wann die Frage erschien, wann aufgedeckt, wievielte Karte. */
    private var shownCard: String? = null
    private var shownAt = 0L
    private var revealedAt = 0L
    private var graded = 0

    init { refresh() }

    fun dismissError() { _error.value = null }

    /** Warteschlange neu lesen; `unpin` wählt die nächste fällige Karte statt der angezeigten. */
    fun refresh(unpin: Boolean = false, showBack: Boolean = false) {
        viewModelScope.launch { load(unpin, showBack) }
    }

    private suspend fun load(unpin: Boolean = false, showBack: Boolean = false) {
        // Auch dieselbe Karte beginnt dann neu (Runde mit einer Karte nach „Nochmal“): Erklärung, Prüfung, Denkzeit.
        if (unpin) { pinned = null; shownCard = null }
        _state.value = store.write { core ->
            val queue = core.studyQueue(deck, utcOffsetMinutes(), false)
            val mode = practice
            // Eigene Runden zeigen auch ausgesetzte Karten.
            val usable = { id: String -> core.card(id)?.takeIf { !it.trashed && !it.archived && (mode != null || !it.suspended) } }
            val ids = mode?.let { kind ->
                round ?: core.practiceRound(deck, kind, utcOffsetMinutes()).toMutableList().also { round = it; roundSize = it.size }
            }
            val keep = pinned?.let(usable)
            if (keep == null) while (ids?.isNotEmpty() == true && usable(ids[0]) == null) ids.removeAt(0)
            val card = keep ?: if (ids != null) ids.firstOrNull()?.let(usable) else queue.dueNow.firstOrNull()
            // Nur für die Fertig-Ansicht: heute gelernt und nächster Termin.
            val overview = if (card == null) core.cardsOverview(utcOffsetMinutes()) else null
            val entry = overview?.decks?.find { it.name == deck }
            pinned = card?.id
            if (card?.id != shownCard) {
                shownCard = card?.id; shownAt = System.currentTimeMillis(); revealedAt = 0
                explanation.value = ""
                verdict.value = null
            }
            ReviewState(
                queue, card, ids?.size ?: (queue.new + queue.learn + queue.review).toInt(), mode, roundSize,
                (entry?.learnedToday ?: overview?.today?.learned ?: 0uL).toInt(),
                if (entry != null) entry.nextInDays else overview?.today?.nextInDays,
                card?.let { core.reviewPreview(it.id) }.orEmpty(),
                showBack && card != null && card.id == keep?.id,
                core.canUndoReview(),
            )
        }
    }

    fun reveal() {
        if (revealedAt == 0L) revealedAt = System.currentTimeMillis()
        _state.value = _state.value?.takeIf { it.card != null }?.copy(showBack = true)
    }

    /** `review`-Telemetrie wie `TELE` in der PWA: Denkzeit, Bewertungszeit, Position, Uhrzeit (nur wenn aufzeichnen an). */
    private suspend fun logReview(card: CardInfo, grade: Int) {
        val now = System.currentTimeMillis()
        val revealed = if (revealedAt > 0) revealedAt else now
        val clamp = { ms: Long -> ms.coerceIn(0, 300_000) }
        val typed = feynman && explanation.value.isNotBlank()
        hints.onReview(grade, clamp(revealed - shownAt), graded, typed)?.let { hint.value = it }
        if (!telemetry()) { graded++; return }
        val at = java.time.LocalDateTime.now()
        runCatching {
            store.logTelemetry(
                "review",
                mapOf(
                    "reviewId" to java.util.UUID.randomUUID().toString(), "cardId" to card.id, "deck" to card.deck,
                    "grade" to grade, "thinkMs" to clamp(revealed - shownAt), "gradeMs" to clamp(now - revealed),
                    "pos" to graded, "hour" to at.hour, "dow" to at.dayOfWeek.value % 7, "typed" to typed,
                    "distracted" to false, "timer" to false,
                    // Auf dieser Karte benutzte Experimente (`TELE.mark`): Feynman-Prüfung.
                    "exp" to if (verdict.value?.cardId == card.id) listOf("feynman") else null,
                ),
            )
        }
        graded++
    }

    /** Bewertung 1 = Nochmal … 4 = Einfach. */
    fun grade(grade: Int) {
        val card = _state.value?.card ?: return
        exclusive {
            store.write { it.reviewCard(card.id, grade.toUByte()) }
            logReview(card, grade)
            // „Nochmal“ kommt am Ende der Runde wieder.
            round?.let { it.remove(card.id); if (grade == 1) it.add(card.id) }
            load(unpin = true)
        }
    }

    /**
     * Schreibende Aktion samt Nachladen; bis die nächste Karte steht, sind weitere gesperrt: Ein Doppeltipp
     * bewertete sonst dieselbe Karte zweimal, „Noch 10“ gab 20, und Rückgängig direkt nach dem Bewerten verlor
     * seine Karte. Lehnt der Kern ab (Karte inzwischen gelöscht), kommt der aktuelle Stand statt der alten Karte.
     */
    private fun exclusive(block: suspend () -> Unit) {
        if (busy) return
        busy = true
        viewModelScope.guarded(_error) {
            try {
                block()
            } catch (e: CoreException) {
                load(showBack = _state.value?.showBack == true)
                throw e
            } finally {
                busy = false
            }
        }
    }

    /** Feynman: Erklärung von der KI gegen die Rückseite prüfen lassen, danach aufdecken. */
    fun check() {
        val card = _state.value?.card ?: return
        val p = prefs ?: return
        val text = explanation.value
        if (text.isBlank()) { hint.value = "Erst erklären — tippen oder diktieren"; return }
        if (checking.value) return
        checking.value = true
        viewModelScope.launch {
            runCatching { checkFeynman(store, p, card, text) }
                .onSuccess { v ->
                    verdict.value = v
                    if (_state.value?.card?.id == card.id) reveal()
                    // `TELE.log("expEvent", …)` wie experimente.js `trackCard("feynman", …)`.
                    if (telemetry()) runCatching {
                        store.logTelemetry("expEvent", mapOf("feature" to "feynman", "cardId" to card.id, "note" to v.result.grade.toInt()))
                    }
                }
                .onFailure { hint.value = "KI nicht erreichbar — später erneut versuchen." }
            checking.value = false
        }
    }

    /** Neue Runde außer der Reihe („Heute Gelerntes“, „Alle Karten“). */
    fun startRound(kind: PracticeKind) {
        practice = kind
        round = null
        refresh(unpin = true)
    }

    /** „Noch 10“: Ziel für heute erhöhen und weiterlernen. */
    fun more() {
        exclusive {
            store.write { it.studyMore(deck, utcOffsetMinutes()) }
            load(unpin = true)
        }
    }

    fun suspend() {
        val card = _state.value?.card ?: return
        exclusive {
            store.write { it.setCardSuspended(card.id, true) }
            round?.remove(card.id)
            load(unpin = true)
        }
    }

    /** Letzte Bewertung zurücknehmen; die Karte kommt wieder, Rückseite verdeckt. */
    fun undo() {
        exclusive {
            val id = store.write { it.undoReview() }
            if (id != null) {
                pinned = id
                shownCard = null
                round?.let { it.remove(id); it.add(0, id) }
            }
            load()
        }
    }
}
