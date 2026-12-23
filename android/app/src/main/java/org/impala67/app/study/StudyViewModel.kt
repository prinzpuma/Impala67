package org.impala67.app.study

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import uniffi.impala_ffi.CardsOverview

/** Stapelübersicht (in der PWA: `anki-overview.js` und ihre Klick-Handler); alle Zahlen kommen fertig aus dem Kern. */
class StudyViewModel(private val store: ImpalaStore) : ViewModel() {
    val data: StateFlow<CardsOverview?> = store.query(Touches.cards) { core -> core.cardsOverview(utcOffsetMinutes()) }

    private val _collapsed = MutableStateFlow<Set<String>>(emptySet())
    val collapsed: StateFlow<Set<String>> = _collapsed.asStateFlow()

    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    fun toggle(name: String) = _collapsed.update { if (name in it) it - name else it + name }

    fun dismissError() { _error.value = null }

    fun create(name: String) = viewModelScope.guarded(_error) { store.write { it.createDeck(name) } }

    fun rename(from: String, to: String) = viewModelScope.guarded(_error) { store.write { it.renameDeck(from, to) } }

    fun duplicate(name: String) = viewModelScope.guarded(_error) { store.write { it.duplicateDeck(name) } }

    fun archive(name: String) = viewModelScope.guarded(_error) { store.write { it.archiveDeck(name) } }

    fun trash(name: String) = viewModelScope.guarded(_error) { store.write { it.trashDeck(name) } }

    /** Stapel unter [target] hängen (`null`: nach oben), wie „hineinziehen“ in der Seitenleiste. */
    fun move(name: String, target: String?) = viewModelScope.guarded(_error) { store.write { it.moveDeck(name, target) } }

    /** Geschwister-Stapel in diese Reihenfolge bringen (Ziehen davor/danach). */
    fun reorder(names: List<String>) = viewModelScope.guarded(_error) { store.write { it.reorderDecks(names) } }
}
