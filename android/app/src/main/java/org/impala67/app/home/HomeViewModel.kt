package org.impala67.app.home

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.settings.DevicePrefs
import org.impala67.app.study.LearningTime
import org.impala67.app.study.SystemZone
import org.impala67.app.study.stats.HomeAnalysis
import org.impala67.app.study.stats.homeAnalysis
import uniffi.impala_ffi.Changes
import uniffi.impala_ffi.HomeRecall
import uniffi.impala_ffi.HomeSheet
import uniffi.impala_ffi.ImpalaCore
import uniffi.impala_ffi.PageSummary
import uniffi.impala_ffi.StudyDayInfo
import uniffi.impala_ffi.StudyLandDay
import uniffi.impala_ffi.StudySummary
import uniffi.impala_ffi.markdownTeaser
import uniffi.impala_ffi.studyLandscape
import uniffi.impala_ffi.studySummary
import java.time.LocalDate
import java.util.TimeZone

/** Sammelt die Daten der Startseite (in der PWA: `renderHome` in render.js). */
@OptIn(ExperimentalCoroutinesApi::class)
class HomeViewModel(private val store: ImpalaStore, private val prefs: DevicePrefs) : ViewModel() {
    /** Minutentakt für Tageswechsel und Begrüßung. */
    private val minute = flow { while (true) { emit(System.currentTimeMillis()); delay(60_000) } }

    /** Fällige Karten, Karte des Tages und Lernzeit gelten je Kalendertag: um Mitternacht neu lesen. */
    private val today = minute.map { LocalDate.now() }.distinctUntilChanged()

    /** Begrüßung nach Tageszeit; baut den Startseiten-Zustand nur beim Wechsel neu statt jede Minute. */
    private val greeting = minute.map { HomeText.greeting() }.distinctUntilChanged()

    private fun <T> daily(relevant: (Changes) -> Boolean, read: (ImpalaCore) -> T): Flow<T> =
        today.flatMapLatest { store.reads(relevant, read) }

    private val pages = store.query(viewModelScope, { Touches.pages(it) || it.hefte.isNotEmpty() }) { core ->
        Pages(core.homeSheets(SHEETS), core.favoritePages().take(6), core.conflictCount().toInt())
    }
    private val cards = daily(Touches.study) { core ->
        val queue = core.studyQueue(null, utcOffsetMinutes(), false)
        val open = (queue.new + queue.review + queue.learn).toUInt()
        Cards(open.toInt(), core.cardsMinutes(open).toInt(), core.hasCards(), core.homeRecall(System.currentTimeMillis(), zone))
    }
    private val learning = store.query(viewModelScope, Touches.learning) { LearningTime(it) }
    private val studyDays = daily(Touches.learning) { core ->
        val days = core.studyDays(System.currentTimeMillis(), StudyTime.DAYS.toUInt(), zone)
        val month = studySummary(days, (StudyTime.DAYS - StudyTime.MONTH).toUInt(), StudyTime.LAST.toUInt(), 0u)
        Study(days, studyLandscape(days), month)
    }
    private val articles = daily(Touches.any(Touches.articles, Touches.settings)) { core ->
        val settings = core.storedSettings()
        val name = settings.userName
        val list = if (settings.homeArticle) core.homeArticles(30u) else emptyList()
        name to list.firstOrNull()
            ?.takeIf { it.readAt == null || it.day == LocalDate.now().toString() }
            ?.let { ArticleState(it, markdownTeaser(it.body), list.size) }
    }

    /** Alle Tagesartikel, neueste zuerst (Verlauf). */
    val history: StateFlow<List<uniffi.impala_ffi.HomeArticleInfo>?> = store.query(viewModelScope, Touches.articles) { it.homeArticles(30u) }

    val state: StateFlow<HomeState?> = combine(
        pages.filterNotNull(), cards,
        combine(learning.filterNotNull(), studyDays, prefs.weekGoalMinutes) { l, s, goal ->
            StudyTime(s.days, s.land, s.month, weekMin = l.week().sum() / 60.0, goalMin = goal, streak = l.streakDays())
        },
        articles, greeting,
    ) { p, c, time, (name, article), greetingText ->
        HomeState(
            greeting = greetingText, name = name, conflictCount = p.conflicts, sheets = p.sheets, pins = p.pins,
            open = c.open, openMin = c.openMin, hasCards = c.hasCards, recall = c.recall, time = time, article = article,
        )
    }.flowOn(Dispatchers.Default).stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    /** Lernanalyse (lernanalyse.js); `null`, solange es noch keine Lerndaten gibt. */
    val analysis: StateFlow<HomeAnalysis?> = combine(
        // Kein `query`: Der Kern ist immer dasselbe Objekt, ein StateFlow meldete geänderte Karten nie weiter.
        store.reads(Touches.cards) { it },
        learning.filterNotNull(),
        prefs.weekGoalMinutes,
    ) { core, time, goal -> core.homeAnalysis(time, goal) }
        .flowOn(Dispatchers.Default)
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    fun cycleGoal(done: (Int) -> Unit) = viewModelScope.launch { done(prefs.cycleWeekGoal()) }

    fun markArticleRead(id: String) = viewModelScope.launch { store.write { it.markHomeArticleRead(id) } }

    private data class Pages(val sheets: List<HomeSheet>, val pins: List<PageSummary>, val conflicts: Int)
    private data class Cards(val open: Int, val openMin: Int, val hasCards: Boolean, val recall: HomeRecall?)
    private data class Study(val days: List<StudyDayInfo>, val land: List<StudyLandDay>, val month: StudySummary)

    private companion object {
        /** Blätter in der Mappe (`HOME_SHEETS`). */
        const val SHEETS = 7u
        val zone = SystemZone()

        fun utcOffsetMinutes() = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60_000
    }
}
