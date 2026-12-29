package org.impala67.app.ui.shell

import org.impala67.app.core.rememberQuery
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.editor.EditorScreen
import org.impala67.app.heft.HeftScreen
import org.impala67.app.ui.desk.LocalDeskNav
import org.impala67.app.ui.desk.PageActions
import org.impala67.app.ui.desk.StatusClock
import uniffi.impala_ffi.PageKind

/** Seite öffnen: Notizen im Editor, Hefte im Heft. Die Art liest der Kern im Hintergrund. */
@Composable
fun PageEntry(store: ImpalaStore, id: String, nav: ShellNav) {
    val navButtons = LocalDeskNav.current
    val kind by produceState<PageKind?>(null, id) { value = withContext(Dispatchers.IO) { store.core.page(id)?.summary?.kind } }
    when (kind) {
        null -> {}
        PageKind.HEFT -> {
            DisposableEffect(id) { nav.immersive = true; onDispose { nav.immersive = false } }
            HeftScreen(
                store, id, navButtons = navButtons, onAi = { nav.aiPanelOpen = true },
            )
        }
        PageKind.NOTE -> EditorScreen(
            store, id, onOpenPage = { nav.open(PageRoute(it)) },
            navButtons = navButtons,
            chromeActions = {
                val favorite by rememberQuery(store, Touches.pagesMeta, id) { it.page(id)?.summary?.favorite == true }
                PageActions(store, nav, id, favorite = favorite == true)
                // Ohne Tab-Leiste (Tabs in der Seitenleiste) steht die Uhr hier.
                if (navButtons != null) StatusClock()
            },
            onToast = nav::toast,
        )
    }
}