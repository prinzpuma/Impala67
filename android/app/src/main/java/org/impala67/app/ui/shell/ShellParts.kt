package org.impala67.app.ui.shell

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.editor.EditorScreen
import org.impala67.app.heft.HeftScreen
import org.impala67.app.ui.desk.LocalDeskNav
import org.impala67.app.ui.desk.PageActions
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
                val favorite by remember(store, id) { store.query(Touches.pagesMeta) { it.page(id)?.summary?.favorite == true } }.collectAsStateWithLifecycle()
                PageActions(store, nav, id, favorite = favorite == true)
            },
            onToast = nav::toast,
        )
    }
}