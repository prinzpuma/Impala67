package org.impala67.app.editor

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import org.impala67.app.core.ImpalaStore
import org.impala67.app.notes.CoverDialog
import org.impala67.app.ui.desk.isNarrowWindow
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space

/**
 * Seite anzeigen und bearbeiten (web/editor.js, render.js `renderPage`): Brotkrumen, Icon, Titel,
 * darunter die Blöcke aus dem Kern. Ein Tipp auf einen Textblock macht ihn zum Eingabefeld; die
 * Werkzeugleiste erscheint über der Tastatur. Gespeichert wird nach ~600 ms Ruhe über `updatePage`.
 *
 * Navigation nur über Rückrufe: [onOpenPage] (Brotkrumen, Rückverweise, Links).
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun EditorScreen(
    store: ImpalaStore,
    pageId: String,
    onOpenPage: (String) -> Unit,
    /** Seiten-Aktionen rechts in der Seitenzeile. */
    chromeActions: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    /** ☰ ‹ › links in der Seitenzeile, wenn die Tab-Leiste darüber fehlt (Tabs in der Seitenleiste). */
    navButtons: (@Composable () -> Unit)? = null,
    onToast: (String) -> Unit = {},
) {
    val vm: EditorViewModel = viewModel(key = "editor:$pageId") { EditorViewModel(store, pageId) }
    val head by vm.header.collectAsStateWithLifecycle()
    val c = Impala.colors
    val narrow = isNarrowWindow()
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { vm.flush() }
    BackHandler(enabled = vm.active != null) { vm.clearActive() }

    val onLink = rememberLinkHandler(store, onOpenPage)
    val pick = rememberMediaPick(vm, onToast)
    val menus = remember(pick) { EditorMenus(SlashState(), LinkState(), pick) }
    val active = vm.active
    val selectedId = active?.takeIf { it.mode == EditMode.Select }?.id
    val editingId = active?.takeIf { it.mode == EditMode.Text }?.id
    val ctx = remember(store, onLink, onOpenPage, selectedId, editingId, menus) {
        ReadContext(
            store = store, onLink = onLink, onOpenPage = onOpenPage,
            selectedId = selectedId,
            editingId = editingId,
            onTap = vm::tap, onEditRaw = vm::editRaw, onToggleTodo = vm::toggleTodo, onToggleOpen = vm::toggleOpen,
            onTableEdit = vm::setTable, onCodeLanguage = vm::setCodeLanguage, note = true,
            editSlot = { block, style, mod -> vm.active?.takeIf { it.id == block.id }?.let { BlockTextField(block, it, vm, menus, style, mod) } },
        )
    }
    val numbers = remember(vm.blocks) { listNumbers(vm.blocks) }
    val list = rememberLazyListState()
    val drag = rememberBlockDrag(vm, list)
    val playback = rememberMediaPlayback()
    var showCover by remember(pageId) { mutableStateOf(false) }
    LaunchedEffect(vm.blocks) { playback.current?.let { if (vm.loaded && !vm.blocks.containsDeep(it)) playback.stop() } }

    Box(modifier.fillMaxSize().imePadding()) {
        when {
            vm.missing -> Text("Seite nicht gefunden.", Modifier.align(Alignment.Center), color = c.text2)
            !vm.loaded -> LoadingIndicator(Modifier.align(Alignment.Center))
            else -> Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
                // Seitenzeile wie `.page-chrome` der PWA – Pfad links, Seiten-Aktionen rechts.
                Row(Modifier.fillMaxWidth().heightIn(min = 38.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    navButtons?.invoke()
                    Breadcrumbs(head, vm.title, onOpenPage, Modifier.weight(1f))
                    chromeActions()
                }
                CompositionLocalProvider(LocalMediaPlayback provides playback) { LazyColumn(
                    Modifier.widthIn(max = 760.dp).fillMaxWidth().weight(1f).dragArea(drag), list,
                    contentPadding = PaddingValues(start = 4.dp, end = 20.dp, top = if (narrow) 20.dp else 56.dp, bottom = 180.dp),
                ) {
                    item(key = "head") {
                        Column(Modifier.padding(start = GUTTER)) {
                            if (head?.page?.archived == true) ArchivedBanner(store, pageId, onToast)
                            val summary = head?.page?.summary
                            if (summary != null && (summary.cover.isNotBlank() || summary.coverImg != null)) {
                                PageCoverBanner(
                                    store = store,
                                    cover = summary.cover,
                                    coverImg = summary.coverImg,
                                    onChange = { showCover = true },
                                    modifier = Modifier.padding(top = Space.s2, bottom = Space.s2),
                                )
                            }
                            PageTitleBlock(head, vm.title, vm::onTitle, vm::focusFirst, onOpenPage)
                            // Datenbank-Seiten zeigen ihre Unterseiten zwischen Titel und Inhalt (render.js).
                            DatabaseView(store, pageId, onOpenPage)
                        }
                    }
                    itemsIndexed(vm.blocks, key = { _, b -> b.id }) { i, b ->
                        val raw = active?.takeIf { it.mode == EditMode.Raw && it.id == b.id }
                        Row(Modifier.then(drag.line(b.id, i == vm.blocks.lastIndex, c.accent)).then(drag.fade(b.id)).padding(vertical = 1.dp)) {
                            BlockGutter(b, vm, menus, drag, onToast)
                            Box(Modifier.weight(1f)) {
                                if (raw != null) RawBlockEditor(b, raw, vm) else ReadBlock(b, ctx, numbers[b.id], i == 0)
                            }
                        }
                    }
                    item(key = "footer") {
                        Box(Modifier.padding(start = GUTTER)) { PageFooter(store, pageId, vm.blocks, onOpenPage, onToast) }
                    }
                    item(key = "tail") {
                        Box(Modifier.fillMaxWidth().heightIn(min = 160.dp).clickable(indication = null, interactionSource = null) { vm.focusEnd() })
                    }
                } }
            }
        }
        AnimatedVisibility(
            visible = vm.active != null && vm.loaded,
            modifier = Modifier.align(Alignment.BottomCenter).padding(12.dp),
            enter = slideInVertically { it } + fadeIn(),
            exit = slideOutVertically { it } + fadeOut(),
        ) { EditorToolbar(vm) }
    }
    LinkPromptDialog(vm)
    if (showCover) CoverDialog(store, pageId) { showCover = false }
}
