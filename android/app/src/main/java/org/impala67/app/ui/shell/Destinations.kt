package org.impala67.app.ui.shell

import androidx.compose.material3.adaptive.ExperimentalMaterial3AdaptiveApi
import androidx.compose.material3.adaptive.navigation3.ListDetailSceneStrategy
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
import org.impala67.app.more.MoreScreen
import org.impala67.app.notes.ArchiveScreen
import org.impala67.app.notes.NotesScreen
import org.impala67.app.notes.TrashScreen
import org.impala67.app.search.SearchScreen
import org.impala67.app.settings.DevicePrefs
import org.impala67.app.settings.SettingsSection
import org.impala67.app.settings.SettingsSections
import org.impala67.app.study.CardArchiveScreen
import org.impala67.app.study.CardBrowserScreen
import org.impala67.app.sync.ConflictsScreen
import org.impala67.app.study.ReviewScreen
import org.impala67.app.study.StudyScreen
import org.impala67.app.study.stats.StatsScreen
import org.impala67.app.graph.GraphScreen
import org.impala67.app.library.PdfViewer

/** Alle Ziele der App: welche Route welchen Bildschirm zeigt und in welchem Bereich (Liste/Detail). */
@OptIn(ExperimentalMaterial3AdaptiveApi::class)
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
    entry<NotesRoute>(metadata = ListDetailSceneStrategy.listPane(detailPlaceholder = {
        Placeholder("Keine Seite gewählt", "Wähle eine Seite aus der Liste.")
    })) {
        NotesScreen(store, onOpenPage = { nav.open(PageRoute(it)) }, onNewPage = { nav.askNewPage(parentId = it) })
    }
    entry<PageRoute>(metadata = ListDetailSceneStrategy.detailPane()) { PageEntry(store, it.id, nav) }
    entry<StudyRoute> {
        StudyScreen(
            store,
            onStudyDeck = { nav.open(ReviewRoute(it)) },
            onBrowse = { deck, card -> nav.open(CardBrowserRoute(deck, card)) },
            onFeynman = { nav.open(ReviewRoute(it, feynman = true)) },
            onStats = { nav.open(StatsRoute) },
            onArchive = { nav.open(CardArchiveRoute) },
            onToast = nav::toast,
        )
    }
    entry<CardArchiveRoute> { CardArchiveScreen(store, onToast = nav::toast) }
    entry<ReviewRoute> { ReviewScreen(store, it.deck, onExit = nav::back, feynman = it.feynman) }
    entry<CardBrowserRoute> {
        CardBrowserScreen(
            store, it.deck, it.card,
            onBack = nav::back,
            onOpenDeck = { deck -> nav.open(CardBrowserRoute(deck)) },
            onStudy = { deck -> nav.open(ReviewRoute(deck)) },
            onFeynman = { deck -> nav.open(ReviewRoute(deck, feynman = true)) },
        )
    }
    entry<StatsRoute> { StatsScreen(store, prefs, onToast = nav::toast) }
    entry<MoreRoute> { MoreScreen(onAction = nav::action) }
    entry<TrashRoute> { TrashScreen(store, onOpenPage = { nav.open(PageRoute(it)) }) }
    entry<ArchiveRoute> { ArchiveScreen(store, onOpenPage = { nav.open(PageRoute(it)) }) }
    entry<LibraryRoute> { LibraryScreen(store, onOpenPage = { nav.open(PageRoute(it)) }, onToast = nav::toast, onOpenPdf = { id, t -> nav.open(PdfRoute(id, t)) }) }
    entry<GraphRoute> {
        GraphScreen(store, prefs, onStudyDeck = { deck -> nav.go(TopLevel.Study); nav.open(ReviewRoute(deck)) }, onToast = nav::toast)
    }
    entry<DailyRoute> { DailyScreen(store, onOpenDay = nav::openDaily) }
    entry<PdfRoute> {
        androidx.compose.runtime.DisposableEffect(it.fileId) { onDispose { nav.immersive = false } }
        PdfViewer(store, it.fileId, it.title, onToggleFullscreen = { nav.immersive = !nav.immersive })
    }
    entry<SearchRoute> {
        SearchScreen(
            store,
            onOpenPage = { id ->
                val newTab = nav.searchInNewTab
                nav.searchInNewTab = false
                nav.back()
                if (newTab) nav.openNewTab(id) else nav.open(PageRoute(id))
            },
            onAction = { nav.searchInNewTab = false; nav.back(); nav.action(it) },
            onClose = { nav.searchInNewTab = false; nav.back() },
        )
    }
    entry<AiRoute> {
        val semantic = semanticIndex()
        ChatView(viewModel { AiChatViewModel(store, prefs, semantic) }, activePageId = null, onOpenSettings = { nav.action("settings") })
    }
    // Chat im eigenen Tab (Tablet): eigener Verlauf, getrennt vom KI-Panel – ein Chat lebt nur an einer Stelle.
    entry<ChatRoute> { route ->
        val semantic = semanticIndex()
        ChatView(viewModel { AiChatViewModel(store, prefs, semantic).also { it.open(route.id) } }, activePageId = null, onOpenSettings = { nav.action("settings") })
    }
    entry<SettingsRoute>(metadata = ListDetailSceneStrategy.listPane(detailPlaceholder = {
        SettingsSection("general", store, prefs, nav::toast)
    })) { SettingsSections(onOpen = { nav.open(SettingsSectionRoute(it)) }) }
    entry<SettingsSectionRoute>(metadata = ListDetailSceneStrategy.detailPane()) {
        SettingsSection(it.section, store, prefs, nav::toast)
    }
    entry<ConflictsRoute> { ConflictsScreen(store, onDone = nav::back) }
}
