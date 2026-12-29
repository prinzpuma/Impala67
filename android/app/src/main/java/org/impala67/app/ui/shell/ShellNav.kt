package org.impala67.app.ui.shell

import android.content.Context
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.runtime.getValue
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
import uniffi.impala_ffi.TabNav
import uniffi.impala_ffi.TabState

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

    // Offene Tabs und ihren Verlauf regelt der Kern, gleich für alle Versionen. Der Stapel von Navigation 3 zeigt
    // davon den sichtbaren Weg: die Schritte zurück bis zur Startseite.
    private val tabNav = TabNav(store.core)
    private var shown by mutableStateOf(tabNav.refresh())
    private var restored = false

    /** Ziele ohne Tab zu ihrem Eintrag im Kern ([entryOf]). */
    private val routes = HashMap<String, NavKey>()

    /** Offene Tabs (in der PWA `S.tabs`): Seiten-IDs, `chat:<id>`. Karteikarten sind wie die Bibliothek eine Ansicht ohne Tab. */
    val tabs: List<String> get() = shown.tabs
    val canGoForward: Boolean get() = shown.forward.isNotEmpty()

    /** Nächste Seitensuche öffnet ihr Ergebnis in einem neuen Tab („In neuem Tab öffnen…“ im „+“-Menü). */
    var searchInNewTab by mutableStateOf(false)

    /** Suche weg, egal wie (Zurück-Geste, Strg+K, anderes Ziel); „in neuem Tab“ gilt nur für diese eine Suche. */
    private fun closeSearch(): Boolean {
        if (backStack.lastOrNull() != SearchRoute) return false
        backStack.removeAt(backStack.lastIndex)
        searchInNewTab = false
        return true
    }

    // funktion: shell.ansichten-ohne-tab
    /** Eintrag im Kern: Ansichten ohne Tab beginnen einen neuen Weg ab Start (`view:`), PDF und Konflikte sind Zwischenschritte. */
    private fun entryOf(key: NavKey): String = tabKey(key) ?: when (key) {
        HomeRoute -> "home"
        is PdfRoute, ConflictsRoute -> "step:$key"
        else -> "view:$key"
    }.also { routes[it] = key }

    /** Neuen Stand zeigen. Die Suche ist eine Ebene darüber und bleibt bei Änderungen im Hintergrund offen. */
    private fun show(next: TabState) {
        shown = next
        val stack = (next.back.asReversed().map { it.entry } + next.current).mapTo(mutableListOf()) { routes[it] ?: tabRoute(it) }
        if (backStack.lastOrNull() == SearchRoute) stack.add(SearchRoute)
        // Was gleich bleibt, nicht anfassen: Der sichtbare Stapel soll nicht grundlos neu zeichnen.
        val same = stack.zip(backStack).takeWhile { (a, b) -> a == b }.size
        while (backStack.size > same) backStack.removeAt(backStack.lastIndex)
        backStack.addAll(stack.drop(same))
    }

    fun open(key: NavKey) {
        if (key == SearchRoute) {
            if (backStack.lastOrNull() != key) backStack.add(key)
            return
        }
        // Die Suche ist kein Verlaufsschritt: Was über ihr aufgeht (Teilen, Shortcut), ersetzt sie.
        closeSearch()
        show(tabNav.open(entryOf(key)))
    }

    /** Seite in einem neuen Tab öffnen (Seiten-⋯ „In neuem Tab öffnen“). */
    fun openNewTab(id: String) = openNewTab(PageRoute(id))

    /** Ziel mit eigenem Tab ([tabKey]) in einem neuen Tab öffnen. */
    fun openNewTab(key: NavKey) {
        closeSearch()
        show(tabNav.openNewTab(entryOf(key)))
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
        show(tabNav.openTab(tab))
    }

    /** Tab schließen; war er sichtbar, rückt der Nachbar samt eigenem Verlauf nach (sonst Start). */
    fun closeTab(tab: String) = show(tabNav.close(tab))

    /** Seiten oder Chats haben sich geändert (auch auf einem anderen Gerät): Tabs von [closed] und von Gelöschtem schließen. */
    fun refresh(closed: List<String>) {
        closed.filter { it in tabs }.forEach(::closeTab)
        show(tabNav.refresh())
    }

    /** [tab] an den Platz von [target] schieben (Tab-Leiste/Seitenleiste: halten und ziehen). */
    fun moveTab(tab: String, target: String) = show(tabNav.moveTab(tab, target))

    /**
     * Gespeicherte Tabs übernehmen (`restoreSession` in tabs.js). Beim frischen Start (nur Start auf dem Stapel)
     * öffnet der aktive Tab; hat Android die App im Hintergrund beendet, bleibt der wiederhergestellte Stapel sichtbar.
     */
    fun restoreSession(startLibrary: Boolean = false) {
        if (restored) return
        restored = true
        val toLibrary = startLibrary && backStack.size == 1
        if (toLibrary) org.impala67.app.library.LibraryViewModel.initialMode = org.impala67.app.library.LibraryMode.HEFTE
        val stack = if (toLibrary) listOf(LibraryRoute) else backStack.filter { it != SearchRoute }
        show(tabNav.restore(stack.map(::entryOf)))
    }

    /** Aktive Seite (für Tab-Leiste und Seitenleiste). */
    val currentPageId: String? get() = (backStack.lastOrNull() as? PageRoute)?.id

    /** Aktiver Tab (`S.activeTabId`), `null` auf Start, Bibliothek, Papierkorb … */
    val currentTab: String? get() = backStack.lastOrNull()?.let(::tabKey)

    /** Zurück; endet immer auf der Startseite (`HomeRoute`). */
    fun back() {
        if (backStack.size <= 1) return
        // Die Suche ist wie die Befehlspalette eine Ebene, kein Verlaufsschritt: „Vor“ öffnet sie nicht erneut.
        if (!closeSearch()) show(tabNav.back())
    }

    /** Vor (`navForward`): das zuletzt mit „Zurück“ verlassene Ziel wieder zeigen. */
    fun forward() = show(tabNav.forward())

    /** Hauptbereich wechseln: Start bleibt unten liegen, damit „Zurück“ immer dort endet. */
    fun go(top: TopLevel) {
        closeSearch()
        val home = tabNav.goHome()
        show(if (top == TopLevel.Home) home else tabNav.open(entryOf(top.route)))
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

/** Welcher Tab zu einem Ziel gehört; `null` = Ziel ohne eigenen Tab (Start, Karteikarten, Bibliothek, Papierkorb …). */
fun tabKey(key: NavKey): String? = when (key) {
    is PageRoute -> key.id
    is ChatRoute -> CHAT_TAB + key.id
    else -> null
}

/** Ziel eines Tabs. */
fun tabRoute(tab: String): NavKey = when {
    tab.startsWith(CHAT_TAB) -> ChatRoute(tab.removePrefix(CHAT_TAB))
    else -> PageRoute(tab)
}
