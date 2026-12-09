package org.impala67.app.study.stats

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.ai.aiComplete
import org.impala67.app.settings.DevicePrefs
import uniffi.impala_ffi.weakSpotCard
import uniffi.impala_ffi.weakSpotRequest

/** Statistik-Tab: Kennzahlen, Lern-Analyse und die Titel der Problemzonen-Seiten. */
data class StatsView(val stats: StatsData, val patterns: PatternData, val titles: Map<String, String>)

class StatsViewModel(private val store: ImpalaStore, private val prefs: DevicePrefs) : ViewModel() {
    val view: StateFlow<StatsView?> = store.query(Touches.any(Touches.cards, Touches.pagesMeta)) { core ->
        val stats = StatsData.from(core.learningStats(deck = null, nowMs = null, zone = org.impala67.app.study.SystemZone()))
        val live = core.recentPages(UInt.MAX_VALUE).associate { it.id to it.title }
        StatsView(stats, core.patterns(live.keys), live)
    }

    private val _busy = MutableStateFlow<String?>(null)
    /** Seite, für die gerade eine Karte entsteht („＋ Karte“). */
    val busy: StateFlow<String?> = _busy.asStateFlow()

    /**
     * „＋ Karte“ (lernmuster.js `cardFromPage`): die KI schreibt eine Abruf-Karte zur schwierigsten Kernidee,
     * sonst eine Standardkarte; sie landet im Stapel „Problemzonen“.
     */
    fun cardFromPage(pageId: String, onDone: (String) -> Unit) {
        if (_busy.value != null) return
        _busy.value = pageId
        viewModelScope.launch {
            val page = runCatching { store.write { it.page(pageId) } }.getOrNull()
            if (page == null) { _busy.value = null; return@launch }
            // Anfrage und Auswertung im Rust-Kern (impala_ai::weak_card); ohne KI-Antwort eine Erklär-Karte.
            val title = page.summary.title
            val request = weakSpotRequest(title, page.content)
            val raw = runCatching { aiComplete(store, prefs, request.prompt, request.system) }.getOrDefault("")
            val card = weakSpotCard(title, raw)
            runCatching {
                store.dispatch("cardCreate", mapOf("id" to java.util.UUID.randomUUID().toString(), "front" to card.front, "back" to card.back, "pageId" to pageId, "deck" to card.deck))
            }.onSuccess { onDone("Karte in „Problemzonen“ angelegt.") }.onFailure { onDone("Karte konnte nicht angelegt werden.") }
            _busy.value = null
        }
    }
}
