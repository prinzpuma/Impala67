package org.impala67.app.ui.shell

import android.content.Context
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.navigation3.runtime.NavBackStack
import androidx.navigation3.runtime.NavKey
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import org.impala67.app.core.ImpalaStore
import org.impala67.app.daily.dailyKey
import org.impala67.app.daily.dailyTitle
import org.impala67.app.share.Incoming
import org.impala67.app.share.importSharedFiles
import org.impala67.app.share.importSharedText
import uniffi.impala_ffi.PageKind
import uniffi.impala_ffi.PageSummary

/** Navigation und App-weite Aktionen, die Bildschirme als Callbacks bekommen. */
class ShellNav(
    private val backStack: NavBackStack<NavKey>,
    internal val scope: CoroutineScope,
    private val store: ImpalaStore,
    private val snackbar: SnackbarHostState,
) {
    /** Heft oder PDF im Vollbild: der schwebende KI-Knopf ist ausgeblendet. */
    var immersive by mutableStateOf(false)

    /** KI-Panel rechts offen (in der PWA `body:not(.panel-collapsed)`), startet zu. */
    var aiPanelOpen by mutableStateOf(false)

    /** Einstellungsfenster offen (wie `.settings-modal-v2`): gewählter Bereich, leer = Übersicht, null = zu. */
    var settingsSection by mutableStateOf<String?>(null)

    /** Einstellungsfenster öffnen, ohne [section] mit der Übersicht. */
    fun openSettings(section: String? = null) { settingsSection = section.orEmpty() }

    /** Offene Tabs (in der PWA `S.tabs`): Seiten-IDs, `chat:<id>`. Karteikarten sind wie die Bibliothek eine Ansicht ohne Tab. */
    val tabs = mutableStateListOf<String>()

    /** Mit „Zurück“ verlassene Ziele für „Vor“ (`S.navHistory` hinter `S.navIndex`); neue Navigation leert sie. */
    private val forwardStack = mutableStateListOf<NavKey>()
    val canGoForward: Boolean get() = forwardStack.isNotEmpty()

    /** Tabspezifischer Verlauf: je Tab ein eigener Zurück/Vor-Stapel mit Home am Boden. */
    private data class TabHistory(val back: MutableList<NavKey>, val forward: MutableList<NavKey>)
    private val tabHistories = mutableMapOf<String, TabHistory>()
    private var activeSlot: String? = null

    /** Nächste Seitensuche öffnet ihr Ergebnis in einem neuen Tab („In neuem Tab öffnen…“ im „+“-Menü). */
    var searchInNewTab by mutableStateOf(false)

    /** Suche weg, egal wie (Zurück-Geste, Strg+K, anderes Ziel); „in neuem Tab“ gilt nur für diese eine Suche. */
    private fun closeSearch(): Boolean {
        if (backStack.lastOrNull() != SearchRoute) return false
        backStack.removeAt(backStack.lastIndex)
        searchInNewTab = false
        return true
    }

    private fun saveActiveSlot() {
        val slot = activeSlot ?: return
        tabHistories[slot] = TabHistory(backStack.filterTo(mutableListOf()) { it != SearchRoute }, forwardStack.toMutableList())
    }

    private fun loadStack(back: List<NavKey>, forward: List<NavKey>) {
        backStack.clear()
        if (back.firstOrNull() != HomeRoute) backStack.add(HomeRoute)
        backStack.addAll(back)
        forwardStack.clear()
        forwardStack.addAll(forward)
    }

    private fun ensureTabHistory(tab: String): TabHistory =
        tabHistories.getOrPut(tab) { TabHistory(mutableListOf(HomeRoute, tabRoute(tab)), mutableListOf()) }

    private fun moveTabHistory(oldId: String, newId: String) {
        if (oldId == newId) return
        tabHistories.remove(oldId)?.let { tabHistories[newId] = it }
        if (activeSlot == oldId) activeSlot = newId
    }

    private fun trimTabs() {
        while (tabs.size > MAX_TABS) {
            val evicted = tabs.removeAt(0)
            tabHistories.remove(evicted)
            if (activeSlot == evicted) activeSlot = null
        }
    }

    fun open(key: NavKey) {
        // Die Suche ist eine Ebene, kein Verlaufsschritt: Was über ihr aufgeht (Teilen, Shortcut), ersetzt sie.
        if (key != SearchRoute) closeSearch()
        if (backStack.lastOrNull() == key) return
        val targetTab = tabKey(key)
        if (targetTab == null) {
            if (key == SearchRoute) {
                backStack.add(key)
                return
            }
            if (activeSlot != null && isStandaloneView(key)) {
                saveActiveSlot()
                activeSlot = null
                loadStack(listOf(HomeRoute, key), emptyList())
                return
            }
            forwardStack.clear()
            backStack.add(key)
            return
        }

        val fromNonTab = activeSlot == null && backStack.size > 1 && tabKey(backStack.last()) == null
        val prevNonTab = if (fromNonTab) backStack.last() else null

        if (targetTab in tabs) {
            if (activeSlot == targetTab) {
                forwardStack.clear()
                backStack.add(key)
                saveActiveSlot()
            } else {
                saveActiveSlot()
                val h = ensureTabHistory(targetTab)
                activeSlot = targetTab
                loadStack(h.back, h.forward)
                if (prevNonTab != null) {
                    if (backStack.lastOrNull() == key && (backStack.size < 2 || backStack[backStack.lastIndex - 1] != prevNonTab)) {
                        forwardStack.clear()
                        backStack.removeLastOrNull()
                        if (backStack.lastOrNull() != prevNonTab) backStack.add(prevNonTab)
                        backStack.add(key)
                    } else if (backStack.lastOrNull() != key) {
                        forwardStack.clear()
                        if (backStack.lastOrNull() != prevNonTab) backStack.add(prevNonTab)
                        backStack.add(key)
                    }
                } else if (backStack.lastOrNull() != key) {
                    forwardStack.clear()
                    backStack.add(key)
                }
                saveActiveSlot()
            }
            return
        }

        val curTab = currentTab
        val curIdx = curTab?.let(tabs::indexOf) ?: -1
        if (curTab != null && curIdx >= 0) {
            tabs[curIdx] = targetTab
            moveTabHistory(curTab, targetTab)
            forwardStack.clear()
            backStack.add(key)
            activeSlot = targetTab
            saveActiveSlot()
        } else {
            tabs.add(targetTab)
            trimTabs()
            forwardStack.clear()
            backStack.add(key)
            activeSlot = targetTab
            saveActiveSlot()
        }
    }

    /** Seite in einem neuen Tab öffnen (Seiten-⋯ „In neuem Tab öffnen“). */
    fun openNewTab(id: String) = openNewTab(PageRoute(id))

    /** Ziel mit eigenem Tab ([tabKey]) in einem neuen Tab öffnen. */
    fun openNewTab(key: NavKey) {
        val tab = tabKey(key) ?: run { open(key); return }
        closeSearch()
        saveActiveSlot()
        if (tab !in tabs) {
            tabs.add(tab)
            trimTabs()
            tabHistories[tab] = TabHistory(mutableListOf(HomeRoute, key), mutableListOf())
        }
        val h = ensureTabHistory(tab)
        activeSlot = tab
        loadStack(h.back, h.forward)
    }

    /** Gibt das KI-Panel einen Chat ab, bevor er in einem eigenen Tab aufgeht (setzt `DeskShell`). */
    var releaseChat: (String) -> Unit = {}

    /** Bestehenden Chat im eigenen Tab öffnen; ein Chat lebt nur an einer Stelle. */
    fun openChatTab(id: String) {
        releaseChat(id)
        openNewTab(ChatRoute(id))
    }

    /** Neuen Chat in einem eigenen Tab beginnen (`startNewChat({ newTab: true })`); die ID vergibt die App. */
    fun openNewChatTab() = openNewTab(ChatRoute(java.util.UUID.randomUUID().toString()))

    /** Tab antippen: in seinen eigenen Verlauf wechseln. */
    fun openTab(tab: String) {
        closeSearch()
        if (activeSlot == tab && currentTab == tab) return
        saveActiveSlot()
        if (tab !in tabs) {
            tabs.add(tab)
            trimTabs()
        }
        val h = ensureTabHistory(tab)
        activeSlot = tab
        loadStack(h.back, h.forward)
        if (currentTab != tab) {
            val route = tabRoute(tab)
            val idx = backStack.indexOfLast { tabKey(it) == tab }
            if (idx >= 0) {
                while (backStack.lastIndex > idx) backStack.removeLastOrNull()
            } else {
                forwardStack.clear()
                backStack.add(route)
            }
            saveActiveSlot()
        }
    }

    /** Tab schließen; war er sichtbar, rückt der Nachbar samt eigenem Verlauf nach (sonst Start). */
    fun closeTab(tab: String) {
        val i = tabs.indexOf(tab)
        if (i < 0) return
        val wasVisible = currentTab == tab
        tabs.removeAt(i)
        tabHistories.remove(tab)
        if (activeSlot == tab) activeSlot = null
        if (!wasVisible) return
        val next = tabs.getOrNull(i) ?: tabs.getOrNull(i - 1)
        if (next != null) openTab(next) else go(TopLevel.Home)
    }

    /** Seiten im Papierkorb oder Archiv (auch von einem anderen Gerät): Tabs schließen, aus jedem Verlauf nehmen. */
    fun dropPages(ids: Set<String>) {
        if (ids.isEmpty()) return
        tabs.filter { it in ids }.forEach(::closeTab)
        for (h in tabHistories.values) dropFrom(h.back, h.forward, ids)
        dropFrom(backStack, forwardStack, ids)
    }

    /** Seiten aus einem Verlauf nehmen; steht danach zweimal dasselbe hintereinander, täte ein Schritt nichts. */
    private fun dropFrom(back: MutableList<NavKey>, forward: MutableList<NavKey>, ids: Set<String>) {
        val gone = { key: NavKey -> key is PageRoute && key.id in ids }
        // Ohne Treffer nichts anfassen: Der sichtbare Stapel soll nicht grundlos neu zeichnen.
        if (back.none(gone) && forward.none(gone)) return
        back.removeAll(gone)
        forward.removeAll(gone)
        for (list in listOf(back, forward)) for (i in list.lastIndex downTo 1) if (list[i] == list[i - 1]) list.removeAt(i)
        while (forward.isNotEmpty() && forward.last() == back.lastOrNull()) forward.removeAt(forward.lastIndex)
    }

    /** Tab an eine andere Stelle schieben (Tab-Leiste/Seitenleiste: halten und ziehen). */
    fun moveTab(from: Int, to: Int) {
        if (from !in tabs.indices || to !in tabs.indices || from == to) return
        tabs.add(to, tabs.removeAt(from))
    }

    /**
     * Gespeicherte Tabs übernehmen (`restoreSession` in tabs.js), solange noch keiner offen ist; beim
     * frischen Start (nur Start auf dem Stapel) öffnet der aktive Tab – sonst der letzte.
     */
    fun restoreSession(saved: List<String>, active: String?, startLibrary: Boolean = false) {
        if (tabs.isNotEmpty()) return
        tabs.addAll(saved.takeLast(MAX_TABS))
        for (t in tabs) ensureTabHistory(t)
        if (backStack.size == 1 && backStack[0] == HomeRoute) {
            if (startLibrary) {
                org.impala67.app.library.LibraryViewModel.initialMode = org.impala67.app.library.LibraryMode.HEFTE
                activeSlot = null
                backStack.add(LibraryRoute)
            } else if (saved.isNotEmpty()) {
                val show = active?.takeIf { it in tabs } ?: tabs.last()
                activeSlot = show
                backStack.add(tabRoute(show))
                saveActiveSlot()
            }
        } else {
            // Android hat die App im Hintergrund beendet und den Stapel wiederhergestellt: Er gehört dem
            // sichtbaren Tab. Ohne Zuordnung ging sein Verlauf beim nächsten Tabwechsel verloren.
            currentTab?.takeIf { it in tabs }?.let {
                activeSlot = it
                saveActiveSlot()
            }
        }
    }

    /** Aktive Seite (für Tab-Leiste und Seitenleiste). */
    val currentPageId: String? get() = (backStack.lastOrNull() as? PageRoute)?.id

    /** Aktiver Tab (`S.activeTabId`), `null` auf Start, Bibliothek, Papierkorb … */
    val currentTab: String? get() = backStack.lastOrNull()?.let(::tabKey)

    /** Zurück; endet immer auf der Startseite (`HomeRoute`). */
    fun back() {
        if (backStack.size <= 1) return
        val leaving = currentTab
        // Die Suche ist wie die Befehlspalette eine Ebene, kein Verlaufsschritt: „Vor“ öffnet sie nicht erneut.
        if (closeSearch()) return
        backStack.removeLastOrNull()?.let(forwardStack::add)
        adoptTab(leaving)
        saveActiveSlot()
    }

    /** Vor (`navForward`): das zuletzt mit „Zurück“ verlassene Ziel wieder zeigen. */
    fun forward() {
        val next = forwardStack.removeLastOrNull() ?: return
        val leaving = currentTab
        backStack.add(next)
        adoptTab(leaving)
        saveActiveSlot()
    }

    private fun adoptTab(leaving: String?) {
        val now = currentTab ?: return
        if (now in tabs) return
        val slot = leaving ?: activeSlot
        val i = slot?.let(tabs::indexOf) ?: -1
        if (i >= 0) {
            tabs[i] = now
            moveTabHistory(slot!!, now)
        } else {
            tabs.add(now)
            trimTabs()
        }
    }

    /** Hauptbereich wechseln: Start bleibt unten liegen, damit „Zurück“ immer dort endet. */
    fun go(top: TopLevel) {
        closeSearch()
        saveActiveSlot()
        activeSlot = null
        forwardStack.clear()
        backStack.clear()
        backStack.add(HomeRoute)
        if (top != TopLevel.Home) backStack.add(top.route)
    }

    fun toast(text: String) { showToast(text) }

    /** Farbige Meldung anzeigen, optional mit Aktionsknopf (z. B. „Rückgängig“). */
    fun showToast(
        text: String,
        tone: ToastTone = ToastTone.Info,
        actionLabel: String? = null,
        onAction: (() -> Unit)? = null,
    ) {
        scope.launch {
            val result = snackbar.showSnackbar(
                ImpalaSnackbarVisuals(
                    message = text,
                    actionLabel = actionLabel,
                    duration = if (onAction != null) SnackbarDuration.Long else SnackbarDuration.Short,
                    tone = tone,
                ),
            )
            if (result == SnackbarResult.ActionPerformed) onAction?.invoke()
        }
    }

    /** Anlege-Auswahl offen (wie `S.pendingNewPage` in der PWA); null = geschlossen. */
    var pendingNewPage by mutableStateOf<NewPageRequest?>(null)

    /** „Neu anlegen“ öffnen: Seite oder Heft wählen, dann anlegen (wie `newPageFlow` in der PWA). */
    fun askNewPage(parentId: String? = null, workspaceId: String? = null, newTab: Boolean = false) {
        pendingNewPage = NewPageRequest(parentId, workspaceId, newTab)
    }

    /** Typ gewählt: Seite bzw. Heft anlegen und öffnen. */
    fun pickNewPage(heft: Boolean) {
        val req = pendingNewPage ?: return
        pendingNewPage = null
        scope.launch {
            val id = store.write {
                if (heft) it.createHeft("Neues Heft", req.parentId, req.workspaceId) else it.createPage("Neue Seite", "", req.parentId, req.workspaceId)
            }
            if (req.newTab) openNewTab(id) else open(PageRoute(id))
        }
    }

    /** Vorlage gewählt: Titel, Inhalt, Icon und Schlagwörter übernehmen (wie `data-tpluse` in der PWA). */
    fun pickTemplate(tpl: PageSummary) {
        val req = pendingNewPage ?: return
        pendingNewPage = null
        scope.launch {
            val id = store.write {
                if (tpl.kind == PageKind.HEFT) return@write it.createHeft(tpl.title, req.parentId, req.workspaceId)
                val content = it.page(tpl.id)?.content.orEmpty()
                it.createPage(tpl.title, content, req.parentId, req.workspaceId)
            }
            if (tpl.icon.isNotEmpty() || tpl.tags.isNotEmpty()) {
                store.write { it.applyTemplateLook(id, tpl.icon, tpl.tags) }
            }
            if (req.newTab) openNewTab(id) else open(PageRoute(id))
        }
    }

    /** Shortcut oder geteilte Inhalte ausführen (siehe [Incoming]). */
    fun receive(incoming: Incoming, context: Context) {
        scope.launch {
            when (incoming) {
                Incoming.NewNote -> open(PageRoute(store.write { it.createPage("Neue Seite", "", null, null) }))
                Incoming.NewHeft -> open(PageRoute(store.write { it.createHeft("Neues Heft", null, null) }))
                Incoming.Study -> { go(TopLevel.Study); open(ReviewRoute()) }
                is Incoming.Text -> open(PageRoute(importSharedText(store, incoming)))
                is Incoming.Files -> {
                    toast("Wird importiert …")
                    importSharedFiles(context, store, incoming.uris)?.let { open(PageRoute(it)) }
                        ?: toast("Die geteilte Datei ließ sich nicht lesen.")
                }
            }
        }
    }

    /** Aktionen aus Seitenleiste und Suche (IDs wie in der PWA). */
    fun action(id: String) = when {
        id == "settings" -> openSettings()
        id == "sync" -> openSettings("sync")
        id.startsWith("setting:") -> openSettings(id.removePrefix("setting:"))
        id == "trash" -> open(TrashRoute)
        id == "archive" -> open(ArchiveRoute)
        id == "library" -> open(LibraryRoute)
        id == "newpage" -> askNewPage()
        id == "cards" -> go(TopLevel.Study)
        id == "cards-manage" -> { go(TopLevel.Study); open(CardBrowserRoute()) }
        id == "search" -> open(SearchRoute)
        id == "newchat" -> openNewChatTab()
        id == "stats" || id == "lernzeit" -> { go(TopLevel.Study); open(StatsRoute()) }
        id == "graph" -> open(GraphRoute)
        id == "daily" -> openDaily(java.time.LocalDate.now())
        id == "daily-calendar" -> open(DailyRoute)
        else -> toast("Folgt mit einem der nächsten Module.")
    }

    /** Tagesseite öffnen, bei Bedarf samt Ordner „Daily Notes“ anlegen (`openDailyNote`). */
    fun openDaily(day: java.time.LocalDate) {
        scope.launch {
            runCatching { store.write { it.openDailyNote(dailyKey(day), dailyTitle(day)) } }
                .onSuccess { open(PageRoute(it)) }
                .onFailure { toast("Tagesseite konnte nicht angelegt werden.") }
        }
    }
}

/** Ziel der Anlege-Auswahl: Eltern, Arbeitsbereich und ob die neue Seite in einem neuen Tab öffnet. */
data class NewPageRequest(val parentId: String?, val workspaceId: String?, val newTab: Boolean)

/** Präfix der Chat-Tabs (`chat:<id>`). */
const val CHAT_TAB = "chat:"

private const val MAX_TABS = 12

/** Welcher Tab zu einem Ziel gehört; `null` = Ziel ohne eigenen Tab (Start, Karteikarten, Bibliothek, Papierkorb …). */
fun tabKey(key: NavKey): String? = when (key) {
    is PageRoute -> key.id
    is ChatRoute -> CHAT_TAB + key.id
    else -> null
}

// funktion: shell.ansichten-ohne-tab
/** Eigenständige Ansichten ohne Tab-Chip, die einen neuen Pfad ab Home beginnen. */
private fun isStandaloneView(key: NavKey): Boolean = when (key) {
    LibraryRoute, TrashRoute, ArchiveRoute, GraphRoute, DailyRoute,
    StudyRoute, is ReviewRoute, is CardBrowserRoute, is StatsRoute, CardArchiveRoute -> true
    else -> false
}

/** Ziel eines Tabs. */
fun tabRoute(tab: String): NavKey = when {
    tab.startsWith(CHAT_TAB) -> ChatRoute(tab.removePrefix(CHAT_TAB))
    else -> PageRoute(tab)
}
