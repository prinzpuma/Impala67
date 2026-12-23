package org.impala67.app.ui.shell

import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.movableContentOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.navigation3.rememberViewModelStoreNavEntryDecorator
import androidx.navigation3.runtime.entryProvider
import androidx.navigation3.runtime.rememberNavBackStack
import androidx.navigation3.runtime.rememberSaveableStateHolderNavEntryDecorator
import androidx.navigation3.ui.NavDisplay
import org.impala67.app.ImpalaApp
import org.impala67.app.core.ImpalaStore
import org.impala67.app.notes.NewPageDialog
import org.impala67.app.settings.DevicePrefs
import org.impala67.app.study.LearningTimeHost
import org.impala67.app.ui.desk.DeskShell

/**
 * Rahmen der App: auf jedem Gerät das Layout der PWA ([DeskShell]), Inhalt über Navigation 3 (Ziele: [appEntries]).
 * Zurück nimmt das oberste Ziel vom Stapel.
 */
@Composable
fun AppShell(store: ImpalaStore, prefs: DevicePrefs) {
    val backStack = rememberNavBackStack(HomeRoute)
    val current = backStack.lastOrNull() ?: HomeRoute
    val snackbar = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    val nav = remember(backStack, store) { ShellNav(backStack, scope, store, snackbar) }

    // Verschiebbar: Je nach Tab-Stil sitzt der Inhalt in [DeskShell] an anderer Stelle. Er zieht mit um, statt neu
    // aufgebaut zu werden – sonst gingen offene Dialoge (z. B. der Scanner) und ihr Zustand verloren.
    val content: @Composable (Modifier) -> Unit = remember(backStack, nav, store, prefs) {
        movableContentOf { m: Modifier ->
            NavDisplay(
                backStack = backStack,
                modifier = m,
                onBack = nav::back,
                entryDecorators = listOf(rememberSaveableStateHolderNavEntryDecorator(), rememberViewModelStoreNavEntryDecorator()),
                entryProvider = entryProvider { appEntries(nav, store, prefs) },
            )
        }
    }
    SideEffect {
        org.impala67.app.diag.Profiler.setScreen(current.javaClass.simpleName.removeSuffix("Route").lowercase())
        org.impala67.app.diag.Profiler.bootReady()
    }
    // Shortcut oder „Teilen mit Impala67“ (MainActivity): einmal ausführen, dann abholen.
    val context = LocalContext.current
    val app = context.applicationContext as ImpalaApp
    val incoming by app.incoming.collectAsStateWithLifecycle()
    LaunchedEffect(incoming) {
        incoming?.let { nav.receive(it, context); app.incoming.value = null }
    }
    if (nav.pendingNewPage != null) NewPageDialog(store, onPick = nav::pickNewPage, onTemplate = nav::pickTemplate) { nav.pendingNewPage = null }
    LearningTimeHost(store, prefs, current, paused = nav.settingsSection != null) {
        DeskShell(store, nav, current, canGoBack = backStack.size > 1, snackbar = snackbar, content = content)
    }
}
