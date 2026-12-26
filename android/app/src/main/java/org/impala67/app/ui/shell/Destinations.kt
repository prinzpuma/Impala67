package org.impala67.app.ui.shell

import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import org.impala67.app.ai.AiChatViewModel
import org.impala67.app.ai.ChatView
import org.impala67.app.ai.semanticIndex
import org.impala67.app.core.ImpalaStore
import org.impala67.app.daily.DailyScreen
import org.impala67.app.heft.HeftThumbnail
import org.impala67.app.home.HomeActions
import org.impala67.app.home.HomeScreen
import org.impala67.app.home.HomeViewModel
import org.impala67.app.library.LibraryScreen
import org.impala67.app.notes.ArchiveScreen
import org.impala67.app.notes.TrashScreen
import org.impala67.app.search.SearchScreen
import kotlinx.coroutines.launch
import org.impala67.app.settings.DevicePrefs
import org.impala67.app.settings.ThemeMode
import org.impala67.app.study.CardArchiveScreen
import org.impala67.app.study.CardBrowserScreen
import org.impala67.app.sync.ConflictsScreen
import org.impala67.app.study.ReviewScreen
import org.impala67.app.study.StudyScreen
import org.impala67.app.study.stats.StatsScreen
import org.impala67.app.graph.GraphScreen
import org.impala67.app.library.PdfViewer
import org.impala67.app.ui.theme.Impala

/** Alle Ziele der App: welche Route welchen Bildschirm zeigt. */
fun EntryProviderScope<NavKey>.appEntries(nav: ShellNav, store: ImpalaStore, prefs: DevicePrefs) {
    entry<HomeRoute> {
        HomeScreen(
            viewModel { HomeViewModel(store, prefs) },
            HomeActions(
                openPage = { nav.open(PageRoute(it)) },
                newPage = { nav.askNewPage() },
                study = { nav.go(TopLevel.Study) },
                settings = { nav.openSettings("home") },
                conflicts = { nav.open(ConflictsRoute) },
                toast = nav::toast,
                heftThumbnail = { id, m -> HeftThumbnail(store, id, m) },
                studyDeck = { nav.go(TopLevel.Study); nav.open(ReviewRoute(it)) },
                syncSettings = { nav.openSettings("sync") },
            ),
        )
    }
    entry<PageRoute> { PageEntry(store, it.id, nav) }
    entry<StudyRoute> {
        StudyScreen(
            store,
            onStart = { nav.open(ReviewRoute(it.deck, it.feynman, it.practice)) },
            onBrowse = { deck, card -> nav.open(CardBrowserRoute(deck, card)) },
            onStats = { nav.open(StatsRoute(it)) },
            onArchive = { nav.open(CardArchiveRoute) },
            onToast = nav::toast,
        )
    }
    entry<CardArchiveRoute> { CardArchiveScreen(store, onToast = nav::toast) }
    entry<ReviewRoute> { ReviewScreen(store, it.deck, onExit = nav::back, feynman = it.feynman, practice = it.practice) }
    entry<CardBrowserRoute> {
        CardBrowserScreen(
            store, it.deck, it.card,
            onBack = nav::back,
            onOpenDeck = { deck -> nav.open(CardBrowserRoute(deck)) },
            onStart = { nav.open(ReviewRoute(it.deck, it.feynman, it.practice)) },
            onStats = { deck -> nav.open(StatsRoute(deck)) },
        )
    }
    entry<StatsRoute> { StatsScreen(store, prefs, it.deck, onToast = nav::toast) }
    entry<TrashRoute> { TrashScreen(store, onToast = nav::toast) }
    entry<ArchiveRoute> { ArchiveScreen(store, onOpenPage = { nav.open(PageRoute(it)) }) }
    entry<LibraryRoute> { LibraryScreen(store, onOpenPage = { nav.open(PageRoute(it)) }, onToast = nav::toast, onOpenPdf = { id, t -> nav.open(PdfRoute(id, t)) }) }
    entry<GraphRoute> {
        GraphScreen(store, prefs, onStudyDeck = { deck -> nav.go(TopLevel.Study); nav.open(ReviewRoute(deck)) }, onOpenPage = { nav.open(PageRoute(it)) })
    }
    entry<DailyRoute> { DailyScreen(store, onOpenDay = nav::openDaily) }
    entry<PdfRoute> {
        androidx.compose.runtime.DisposableEffect(it.fileId) { onDispose { nav.immersive = false } }
        PdfViewer(store, it.fileId, it.title, onToggleFullscreen = { nav.immersive = !nav.immersive })
    }
    entry<SearchRoute> {
        val isDark = Impala.colors.isDark
        SearchScreen(
            store,
            onOpenPage = { id ->
                val newTab = nav.searchInNewTab
                nav.searchInNewTab = false
                nav.back()
                if (newTab) nav.openNewTab(id) else nav.open(PageRoute(id))
            },
            onOpenChat = { id -> nav.searchInNewTab = false; nav.back(); nav.openChatTab(id) },
            onAction = { id ->
                nav.searchInNewTab = false
                nav.back()
                if (id == "toggle-theme") {
                    nav.scope.launch { prefs.setThemeMode(if (isDark) ThemeMode.LIGHT else ThemeMode.DARK) }
                } else {
                    nav.action(id)
                }
            },
            onClose = { nav.searchInNewTab = false; nav.back() },
        )
    }
    // Chat im eigenen Tab: eigener Verlauf, getrennt vom KI-Panel – ein Chat lebt nur an einer Stelle.
    entry<ChatRoute> { route ->
        val semantic = semanticIndex()
        val app = LocalContext.current.applicationContext
        ChatView(viewModel { AiChatViewModel(app, store, prefs, semantic).also { it.open(route.id) } }, activePageId = null, onOpenSettings = { nav.action("settings") }, wide = true)
    }
    entry<ConflictsRoute> { ConflictsScreen(store, onDone = nav::back) }
}
