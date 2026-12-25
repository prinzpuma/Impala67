package org.impala67.app.home

import org.impala67.app.study.SystemZone
import uniffi.impala_ffi.HomeArticleInfo
import uniffi.impala_ffi.HomeRecall
import uniffi.impala_ffi.HomeSheet
import uniffi.impala_ffi.PageSummary
import uniffi.impala_ffi.StudyDayInfo
import uniffi.impala_ffi.StudyLandDay
import uniffi.impala_ffi.StudySummary
import java.time.LocalTime
import kotlin.math.roundToInt

/** Alles, was die Startseite zeigt – fertig berechnet (wie die Daten für `homeViewHtml`). */
data class HomeState(
    val greeting: String,
    val name: String,
    val conflictCount: Int,
    /** Zuletzt bearbeitete Seiten, neueste zuerst. */
    val sheets: List<HomeSheet>,
    val pins: List<PageSummary>,
    /** Fällige Karten (neu + Wiederholung + Lernschritte). */
    val open: Int,
    /** Geschätzte Minuten für [open] Karten. */
    val openMin: Int,
    val hasCards: Boolean,
    val recall: HomeRecall?,
    val time: StudyTime,
    val article: ArticleState?,
)

/** Lernzeit-Karte: 8 Wochen, Wochenziel und die Auswertung der letzten 4 Wochen. */
data class StudyTime(
    val days: List<StudyDayInfo>,
    val land: List<StudyLandDay>,
    val month: StudySummary,
    val weekMin: Double,
    val goalMin: Int,
    /** Lerntage in Folge. */
    val streak: Int,
) {
    val todayMin get() = days.lastOrNull()?.minutes ?: 0.0
    val goalPct get() = (weekMin / goalMin * 100).roundToInt().coerceIn(0, 100)

    companion object {
        const val DAYS = 56
        const val LAST = DAYS - 1
        const val MONTH = 28
    }
}

/** Tagesartikel: offen (ungelesen oder von heute) oder nur noch als Hinweis „gelesen“. */
data class ArticleState(val article: HomeArticleInfo, val teaser: String, val count: Int) {
    val read get() = article.readAt != null
}

/** Texte und Zeitangaben wie in home-view.js; Begrüßung, relative Zeit und Dauer aus dem Kern. */
object HomeText {
    private val zone = SystemZone()

    fun greeting(now: LocalTime = LocalTime.now()) = uniffi.impala_ffi.greeting(now.hour.toUInt())

    /** `when()`: „gerade eben“, „vor 5 Min.“, „heute 14:02“, „gestern …“, Wochentag, Datum. */
    fun whenText(iso: String): String = uniffi.impala_ffi.relativeTime(iso, System.currentTimeMillis(), zone)

    /** `dur()`: „45 Min“, „2 h“, „1 h 30“, mit geschützten Leerzeichen: Eine Dauer bricht nie um. */
    fun dur(minutes: Double): String = uniffi.impala_ffi.formatDuration(minutes.roundToInt().toDouble()).replace(' ', '\u00A0')
}
