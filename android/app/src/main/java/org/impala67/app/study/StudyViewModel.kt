package org.impala67.app.study

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import uniffi.impala_ffi.CardsOverview
import uniffi.impala_ffi.DeckEntry

/** Übersicht samt eingeklappter Stapel. */
data class DeckData(val overview: CardsOverview, val collapsed: Set<String>)

/** Stapelübersicht (in der PWA: `anki-overview.js` und ihre Klick-Handler); alle Zahlen kommen fertig aus dem Kern. */
class StudyViewModel(private val store: ImpalaStore) : ViewModel() {
    /** Eingeklappt ist der Standard; gemerkt wie in der PWA (`collapse.js`, Schlüssel `deck:NAME`, synchronisiert). */
    val data: StateFlow<DeckData?> = store.query(viewModelScope, Touches.any(Touches.cards, Touches.ui)) { core ->
        val overview = core.cardsOverview(utcOffsetMinutes())
        val open = core.treeOpen()
        DeckData(overview, overview.decks.filter { it.hasKids && open["deck:${it.name}"] != true }.map { it.name }.toSet())
    }

    /** Daten des Diagramms; wird nur gelesen, solange die Startseite sichtbar ist. */
    val diagram: StateFlow<DiagramData?> = store.query(viewModelScope, Touches.cards) { core -> loadDiagram(core) }

    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    fun toggle(e: DeckEntry) = viewModelScope.guarded(_error) { store.write { it.setTreeOpen("deck:${e.name}", e.collapsed) } }

    /** „Noch 10“: Ziel für heute erhöhen, danach [then] (Lernen öffnen). */
    fun more(deck: String?, then: () -> Unit) = viewModelScope.guarded(_error) {
        store.write { it.studyMore(deck, utcOffsetMinutes()) }
        then()
    }

    fun dismissError() { _error.value = null }

    fun create(name: String) = viewModelScope.guarded(_error) { store.write { it.createDeck(name) } }

    fun rename(from: String, to: String) = viewModelScope.guarded(_error) { store.write { it.renameDeck(from, to) } }

    fun archive(name: String) = viewModelScope.guarded(_error) { store.write { it.archiveDeck(name) } }

    fun trash(name: String) = viewModelScope.guarded(_error) { store.write { it.trashDeck(name) } }

    /** Stapel unter [target] hängen (`null`: nach oben), wie „hineinziehen“ in der Seitenleiste. */
    fun move(name: String, target: String?) = viewModelScope.guarded(_error) { store.write { it.moveDeck(name, target) } }

    /** Geschwister-Stapel in diese Reihenfolge bringen (Ziehen davor/danach). */
    fun reorder(names: List<String>) = viewModelScope.guarded(_error) { store.write { it.reorderDecks(names) } }
}
