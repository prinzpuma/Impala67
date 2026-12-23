package org.impala67.app.library

import android.content.Context
import android.net.Uri
import androidx.annotation.DrawableRes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import uniffi.impala_ffi.HeftFolder
import uniffi.impala_ffi.PageKind
import uniffi.impala_ffi.PageSummary
import uniffi.impala_ffi.WorkspaceInfo

enum class LibraryMode(val label: String, @DrawableRes val icon: Int) {
    NOTION("Notion", R.drawable.ic_i_note),
    HEFTE("GoodNotes", R.drawable.ic_i_notebook),
    ARCHIVE("Archiv", R.drawable.ic_i_archive),
}

data class TreeRow(val page: PageSummary, val depth: Int, val hasKids: Boolean, val collapsed: Boolean)
data class TreeSectionData(val workspace: WorkspaceInfo, val rows: List<TreeRow>, val pageCount: Int, val heftCount: Int)
data class NotionLoaded(val all: Int, val fav: Int, val pdf: Int, val tpl: Int, val sections: List<TreeSectionData>)
data class ArchiveLoaded(val all: Int, val page: Int, val heft: Int, val shown: List<PageSummary>)

sealed interface ShelfEntry {
    val key: String
    data class Folder(val folder: HeftFolder, val count: Int) : ShelfEntry { override val key = "f:${folder.id}" }
    data class Heft(val page: PageSummary, val pages: Int) : ShelfEntry { override val key = "p:${page.id}" }
}

data class ShelfLoaded(val path: List<HeftFolder>, val entries: List<ShelfEntry>, val folderCount: Int, val heftCount: Int, val total: Int, val rootFolders: List<HeftFolder>)

/** Bibliothek (web/library.js & LibraryScreen.swift): Notion-Baum, Heft-Regal und Archiv. */
@OptIn(ExperimentalCoroutinesApi::class)
class LibraryViewModel(val store: ImpalaStore) : ViewModel() {
    var mode by mutableStateOf(initialMode.also { initialMode = LibraryMode.NOTION })
    private val _query = MutableStateFlow("")
    val query: StateFlow<String> = _query
    private val _smartFilter = MutableStateFlow("all")
    val smartFilter: StateFlow<String> = _smartFilter
    private val _archiveFilter = MutableStateFlow("all")
    val archiveFilter: StateFlow<String> = _archiveFilter
    private val _folder = MutableStateFlow<String?>(null)
    val folder: StateFlow<String?> = _folder

    val counts: StateFlow<Pair<Int, Int>?> = store.query(viewModelScope, Touches.pagesMeta) { core ->
        val all = core.recentPages(UInt.MAX_VALUE)
        val hefte = all.count { it.kind == PageKind.HEFT }
        (all.size - hefte) to hefte
    }

    val notionData: StateFlow<NotionLoaded?> = combine(_smartFilter, _query) { f, q -> f to q }.flatMapLatest { (smart, q) ->
        store.reads(Touches.any(Touches.pagesMeta, Touches.ui)) { core ->
            val v = core.libraryNotionView(smart, q)
            val allPages = core.recentPages(UInt.MAX_VALUE)
            val wsPages = HashMap<String, Int>()
            val wsHefte = HashMap<String, Int>()
            for (p in allPages) {
                val ws = p.workspaceId.ifEmpty { "default" }
                if (p.kind == PageKind.HEFT) wsHefte[ws] = (wsHefte[ws] ?: 0) + 1
                else wsPages[ws] = (wsPages[ws] ?: 0) + 1
            }
            val sections = v.sections.map { sec ->
                val wsId = sec.workspace.id.ifEmpty { "default" }
                val pCount = wsPages[wsId] ?: if (v.sections.size == 1) allPages.count { it.kind != PageKind.HEFT } else 0
                val hCount = wsHefte[wsId] ?: if (v.sections.size == 1) allPages.count { it.kind == PageKind.HEFT } else 0
                TreeSectionData(sec.workspace, sec.rows.map { r -> TreeRow(r.page, r.depth.toInt(), r.hasKids, r.collapsed) }, pCount, hCount)
            }
            NotionLoaded(v.allCount.toInt(), v.favCount.toInt(), v.pdfCount.toInt(), v.tplCount.toInt(), sections)
        }
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    val shelf: StateFlow<ShelfLoaded?> = combine(_folder, _query) { id, q -> id to q }.flatMapLatest { (id, q) ->
        store.reads({ c -> Touches.pagesMeta(c) || c.heftFolders }) { core ->
            val s = core.libraryHeftShelf(id, "all", q)
            val entries = s.folders.map { ShelfEntry.Folder(it.folder, it.count.toInt()) } +
                s.shown.map { ShelfEntry.Heft(it.page, it.pagesCount.toInt()) }
            ShelfLoaded(s.crumbs, entries, s.folders.size, s.shown.size, entries.size, core.heftFolders(null))
        }
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    val archived: StateFlow<ArchiveLoaded?> = combine(_archiveFilter, _query) { f, q -> f to q }.flatMapLatest { (f, q) ->
        store.reads(Touches.pagesMeta) { core ->
            val v = core.libraryArchiveView(f, q)
            ArchiveLoaded(v.allCount.toInt(), v.pageCount.toInt(), v.heftCount.toInt(), v.shown)
        }
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    fun setQuery(q: String) { _query.value = q }
    fun setSmartFilter(f: String) { _smartFilter.value = f }
    fun setArchiveFilter(f: String) { _archiveFilter.value = f }
    fun openFolder(id: String?) { _folder.value = id }
    fun toggleTreeOpen(row: TreeRow) = launch { store.write { it.setTreeOpen(row.page.id, row.collapsed) } }

    suspend fun createPage(): String = store.write { it.createPage("", "", null, null) }
    suspend fun importPdf(name: String, bytes: ByteArray): String = store.importPdfPage(name, bytes)
    fun createFolder(title: String) = launch { store.write { it.heftFolderCreate(title.trim(), _folder.value) } }
    fun deleteFolder(id: String) = launch {
        store.write { it.heftFolderDelete(id) }
        if (_folder.value == id) _folder.value = null
    }

    suspend fun createHeft(title: String, cover: String, imageBytes: ByteArray?): String {
        val id = store.write { it.createHeft(title.trim().ifEmpty { "Neues Heft" }, null, null) }
        if (imageBytes != null) {
            store.write { it.setCoverImage(id, imageBytes, "image/jpeg", "Cover.jpg") }
        } else {
            store.write { it.setPageCover(id, cover) }
        }
        _folder.value?.let { f -> store.write { it.heftMoveToFolder(id, f, null) } }
        return id
    }

    fun setCover(id: String, preset: String?) = launch {
        store.write { it.setPageCover(id, preset) }
    }

    fun setCoverImage(context: Context, id: String, uri: Uri) = launch {
        val bytes = encodeCoverJpeg(context, uri) ?: return@launch
        store.write { it.setCoverImage(id, bytes, "image/jpeg", "Cover.jpg") }
    }

    fun moveToFolder(heftId: String, folderId: String?) = launch { store.write { it.heftMoveToFolder(heftId, folderId, null) } }
    fun toggleFavorite(page: PageSummary) = launch { store.write { it.setPageFavorite(page.id, !page.favorite) } }
    fun archive(id: String, archived: Boolean) = launch { store.write { if (archived) it.unarchivePage(id) else it.archivePage(id) } }
    fun trash(id: String) = launch { store.write { it.trashPage(id) } }

    private fun launch(block: suspend () -> Unit) = viewModelScope.launch { runCatching { block() } }

    companion object {
        var initialMode = LibraryMode.NOTION
        val COVER_PRESETS = listOf(
            "sunset" to (0xFFC48467 to 0xFF9D5A41),
            "ocean" to (0xFF4F6D93 to 0xFF2F4668),
            "forest" to (0xFF8BA67C to 0xFF5D7A55),
            "grape" to (0xFF9A6B8C to 0xFF6C4461),
            "mono" to (0xFF32302E to 0xFF1F1D1B),
        )
    }
}
