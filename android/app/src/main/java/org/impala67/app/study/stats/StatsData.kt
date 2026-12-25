package org.impala67.app.study.stats

import java.time.DayOfWeek
import java.time.LocalDate
import java.time.temporal.TemporalAdjusters
import kotlin.math.roundToInt
import uniffi.impala_ffi.LearningStats
import uniffi.impala_ffi.StatsTexts

data class Bestand(val neu: Int, val lernen: Int, val wiederholen: Int, val ausgesetzt: Int)
data class DeckRow(val n: Int, val due: Int, val rate: Double?)
data class DayCount(val day: LocalDate, val n: Int)

/** Kennzahlen des Statistik-Tabs; alle Sätze und Beschriftungen stehen fertig in [texts]. */
data class StatsData(
    val bestand: Bestand,
    val n: Int,
    val decks: List<DeckRow>,
    val series: List<DayCount>,
    val forecast: List<Int>,
    val perDay: Map<LocalDate, Int>,
    /** Oft vergessene Karten (ID, Stapel). */
    val hard: List<Pair<String, String>>,
    val texts: StatsTexts,
) {
    companion object {
        fun from(stats: LearningStats) = StatsData(
            bestand = Bestand(
                stats.bestand.neu.toInt(), stats.bestand.lernen.toInt(),
                stats.bestand.wiederholen.toInt(), stats.bestand.ausgesetzt.toInt(),
            ),
            n = stats.n.toInt(),
            decks = stats.decks.map { DeckRow(it.n.toInt(), it.due.toInt(), it.rate) },
            series = stats.series.map { DayCount(LocalDate.parse(it.date), it.n.toInt()) },
            forecast = stats.forecast.map { it.n.toInt() },
            perDay = stats.heatmap.associate { LocalDate.parse(it.date) to it.n.toInt() },
            hard = stats.hard.map { it.id to it.deck },
            texts = stats.texts,
        )
    }
}

fun pct(x: Double) = "${(x * 100).roundToInt()} %"

/** Erste Montag-Spalte der Heatmap (53 Wochen bis heute). */
fun heatmapStart(today: LocalDate): LocalDate = today.minusDays(364).with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY))

/** Farbstufe einer Heatmap-Zelle (0–4). */
fun heatLevel(n: Int) = when { n == 0 -> 0; n < 5 -> 1; n < 15 -> 2; n < 30 -> 3; else -> 4 }
