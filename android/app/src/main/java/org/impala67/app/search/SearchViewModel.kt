package org.impala67.app.search

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapLatest
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.search.SearchText.ACTIONS
import org.impala67.app.search.SearchText.PAGES
import org.impala67.app.search.SearchText.RECENT
import org.impala67.app.search.SearchText.SETTINGS
import org.impala67.app.settings.SettingsCatalog
import java.util.TimeZone

/** Treffer und der Text, zu dem sie gehören: Während des Tippens hinken sie kurz hinterher. */
data class SearchFound(val query: String, val sections: List<SearchSection>)

/**
 * Treffer für die Suche (in der PWA: `gather` in search.js). Der Kern liefert die fertigen
 * Paletten-Seitentreffer (`palettePages`) und filtert die Schnell-Aktionen (`filteredActions`).
 * Entprellt (150 ms), Abfragen im Hintergrund.
 */
@OptIn(FlowPreview::class, ExperimentalCoroutinesApi::class)
class SearchViewModel(private val store: ImpalaStore) : ViewModel() {
    private val query = MutableStateFlow("")
    private val dark = MutableStateFlow(false)

    fun setQuery(text: String) {
        query.value = text
    }

    fun setDark(isDark: Boolean) {
        dark.value = isDark
    }

    /** `null` bis zum ersten Ergebnis; sonst die Abschnitte (leer: „Nichts gefunden“) samt ihrem Suchtext. */
    val found: StateFlow<SearchFound?> = combine(
        query.debounce { if (it.isBlank()) 0L else DEBOUNCE_MS },
        // Nur Seiten, Chats und Karten, gesammelt: Ein Sync meldet Hunderte Änderungen, und jede suchte neu.
        store.changes.filter { it.everything || RELEVANT(it) }.map { }.debounce(CHANGES_MS).onStart { emit(Unit) },
        dark,
    ) { text, _, isDark -> text to isDark }
        .mapLatest { (text, isDark) -> withContext(Dispatchers.IO) { SearchFound(text, load(text, isDark)) } }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    private fun load(text: String, isDark: Boolean): List<SearchSection> {
        val core = store.core
        val ql = text.trim()
        val offset = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60_000
        val queue = core.studyQueue(null, offset, false)
        val due = (queue.new + queue.review + queue.learn).toInt()

        val pages = core.palettePages(ql, RECENT_LIMIT).map { hit ->
            SearchRow.Page(hit.summary, hit.archived, hit.snippet)
        }
        // Ohne Suchtext die letzten drei, sonst Titel- und Inhaltstreffer (search.js).
        val chats = core.paletteChats(ql, true, if (ql.isEmpty()) 3u else 5u).map(SearchRow::Chat)
        val settings = if (ql.isNotEmpty()) SettingsCatalog.search(ql).take(4).map(SearchRow::Setting) else emptyList()
        val actions = SearchText.filteredActions(due, ql, isDark)

        return buildList {
            if (pages.isNotEmpty()) add(SearchSection(if (ql.isEmpty()) RECENT else PAGES, pages))
            if (chats.isNotEmpty()) add(SearchSection(SearchText.CHATS, chats))
            if (settings.isNotEmpty()) add(SearchSection(SETTINGS, settings))
            if (actions.isNotEmpty()) add(SearchSection(ACTIONS, actions))
        }
    }

    private companion object {
        const val DEBOUNCE_MS = 150L
        const val CHANGES_MS = 300L
        val RELEVANT = Touches.any(Touches.pages, Touches.cards, Touches.chats)
        const val RECENT_LIMIT = 6u
    }
}
