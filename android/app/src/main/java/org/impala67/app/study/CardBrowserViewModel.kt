package org.impala67.app.study

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.study.stats.LearnData
import uniffi.impala_ffi.CardInfo
import uniffi.impala_ffi.StudyQueue
import uniffi.impala_ffi.markdownCardLine

/** Zeile der Kartenliste: Klartext für Suche und Liste, dazu Lernstand (Vergessen, Abstand in Tagen). */
data class BrowserCard(val card: CardInfo, val frontText: String, val backText: String, val lapses: Int, val stability: Double)

/** Kartenliste (web/anki-cards.js): alle aktiven Karten, Suche, Filter und Sortierung lokal. */
class CardBrowserViewModel(private val store: ImpalaStore, deck: String?) : ViewModel() {
    val cards: StateFlow<List<BrowserCard>?> = store.query(viewModelScope, Touches.cards) { core ->
        val srs = LearnData.parse(core.learningStatsJson()).cards.associateBy { it.id }
        core.decks().flatMap { core.cardsInDeck(it.name) }.distinctBy { it.id }.map {
            BrowserCard(it, markdownCardLine(it.front), markdownCardLine(it.back), srs[it.id]?.lapses ?: 0, srs[it.id]?.stability ?: 0.0)
        }
    }

    /** Was im Stapel heute offen ist und wie viel über der Tagesportion wartet. */
    val queue: StateFlow<StudyQueue?> = store.query(viewModelScope, Touches.cards) { it.studyQueue(deck, utcOffsetMinutes(), false) }

    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    fun dismissError() { _error.value = null }

    fun setSuspended(card: CardInfo, suspended: Boolean) =
        viewModelScope.guarded(_error) { store.write { it.setCardSuspended(card.id, suspended) } }

    fun trash(card: CardInfo) = viewModelScope.guarded(_error) { store.write { it.trashCard(card.id) } }
}
