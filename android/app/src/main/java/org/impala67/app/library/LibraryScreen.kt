package org.impala67.app.library

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import kotlinx.coroutines.launch
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.notes.pageTitle
import org.impala67.app.ui.theme.Impala
import uniffi.impala_ffi.PageSummary

/** Bibliothek (`web/library.js`): einheitliche Kopfzeile, offener Seitenbaum, GoodNotes-Regal und Archiv. */
@Composable
fun LibraryScreen(
    store: ImpalaStore,
    onOpenPage: (String) -> Unit,
    onToast: (String) -> Unit,
    modifier: Modifier = Modifier,
    onOpenPdf: ((fileId: String, title: String) -> Unit)? = null,
) {
    val vm: LibraryViewModel = viewModel { LibraryViewModel(store) }
    val counts by vm.counts.collectAsStateWithLifecycle()
    val query by vm.query.collectAsStateWithLifecycle()
    val notion by vm.notionData.collectAsStateWithLifecycle()
    val smart by vm.smartFilter.collectAsStateWithLifecycle()
    val shelf by vm.shelf.collectAsStateWithLifecycle()
    val folderId by vm.folder.collectAsStateWithLifecycle()
    val archived by vm.archived.collectAsStateWithLifecycle()
    val archiveFilter by vm.archiveFilter.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val compact = Impala.appearance.compact
    var newHeftOpen by remember { mutableStateOf(false) }
    var newFolderOpen by remember { mutableStateOf(false) }

    val openPage: (PageSummary) -> Unit = { p ->
        val pdfId = p.pdfId
        if (pdfId != null && onOpenPdf != null) onOpenPdf(pdfId, pageTitle(p)) else onOpenPage(p.id)
    }

    val subbarCount = when (vm.mode) {
        LibraryMode.NOTION -> counts?.let { (p, h) ->
            "$p ${if (p == 1) "Seite" else "Seiten"} · $h ${if (h == 1) "Heft" else "Hefte"}"
        }.orEmpty()
        LibraryMode.HEFTE -> shelf?.let { s ->
            val f = if (s.folderCount > 0) "${s.folderCount} Ordner · " else ""
            "$f${s.heftCount} ${if (s.heftCount == 1) "Heft" else "Hefte"}"
        }.orEmpty()
        LibraryMode.ARCHIVE -> archived?.let { a ->
            "${a.all} ${if (a.all == 1) "Eintrag" else "Einträge"}"
        }.orEmpty()
    }

    val subbarLeft: (@Composable () -> Unit)? = when (vm.mode) {
        LibraryMode.NOTION -> {
            val d = notion
            val allChips = listOf(
                FilterChipItem("all", "Alle", d?.all ?: 0),
                FilterChipItem("fav", "Favoriten", d?.fav ?: 0),
                FilterChipItem("pdf", "PDFs", d?.pdf ?: 0),
                FilterChipItem("tpl", "Vorlagen", d?.tpl ?: 0),
            ).filter { it.id == "all" || it.count > 0 || it.id == smart }
            if (allChips.size > 1) ({ LibFilterChips(allChips, smart, compact, vm::setSmartFilter) }) else null
        }
        LibraryMode.HEFTE -> ({ ShelfCrumbs(query, shelf?.path.orEmpty(), folderId, vm::openFolder) })
        LibraryMode.ARCHIVE -> {
            val a = archived
            val chips = listOf(
                FilterChipItem("all", "Alle", a?.all ?: 0),
                FilterChipItem("hefte", "Hefte", a?.heft ?: 0, R.drawable.ic_i_notebook),
                FilterChipItem("pages", "Seiten", a?.page ?: 0, R.drawable.ic_i_note),
            )
            ({ LibFilterChips(chips, archiveFilter, compact, vm::setArchiveFilter) })
        }
    }

    BoxWithConstraints(modifier.fillMaxSize().background(Impala.colors.panel)) {
        val narrow = maxWidth < 640.dp
        val padH = if (narrow) (if (compact) 12.dp else 16.dp) else (maxWidth * 0.045f).coerceIn(28.dp, 72.dp)
        val padTop = if (narrow) (if (compact) 14.dp else 20.dp) else (if (compact) 24.dp else 36.dp)
        val padBottom = if (narrow) 32.dp else 48.dp

        Column(Modifier.fillMaxSize().padding(horizontal = padH).padding(top = padTop, bottom = padBottom)) {
            LibraryHeader(
                mode = vm.mode,
                onModeChange = { next ->
                    vm.mode = next
                    if (next != LibraryMode.HEFTE) vm.openFolder(null)
                    vm.setQuery("")
                },
                query = query,
                onQueryChange = vm::setQuery,
                narrow = narrow,
                compact = compact,
                onNewPage = {
                    scope.launch {
                        runCatching { vm.createPage() }
                            .onSuccess(onOpenPage)
                            .onFailure { onToast("Seite konnte nicht erstellt werden.") }
                    }
                },
                onNewHeft = { newHeftOpen = true },
                onNewFolder = { newFolderOpen = true },
                subbarLeft = subbarLeft,
                subbarCount = subbarCount,
            )
            Box(Modifier.weight(1f).fillMaxWidth()) {
                when (vm.mode) {
                    LibraryMode.NOTION -> NotionTreeContent(vm, notion, narrow, compact, openPage, onOpenPage)
                    LibraryMode.HEFTE -> HeftShelfContent(vm, shelf, query, folderId, compact, onOpenPage)
                    LibraryMode.ARCHIVE -> ArchiveListContent(vm, archived, narrow, compact, openPage)
                }
            }
        }
    }

    if (newFolderOpen) NewFolderDialog({ newFolderOpen = false }) { vm.createFolder(it); newFolderOpen = false }
    if (newHeftOpen) NewHeftDialog({ newHeftOpen = false }) { title, cover, imgBytes ->
        newHeftOpen = false
        scope.launch { runCatching { vm.createHeft(title, cover, imgBytes) }.onSuccess(onOpenPage) }
    }
}
