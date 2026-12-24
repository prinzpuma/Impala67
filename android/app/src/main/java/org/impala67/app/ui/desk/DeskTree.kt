package org.impala67.app.ui.desk

import uniffi.impala_ffi.ImpalaCore
import uniffi.impala_ffi.PageKind
import uniffi.impala_ffi.PageSummary

/**
 * Seitenbaum der Seitenleiste (in der PWA: `renderSidebar` in render.js): Favoriten oben, darunter je
 * Arbeitsbereich die Seiten in Benutzer-Reihenfolge. Die sichtbaren Zeilen löst der Kern auf (`sidebarTreeRows`).
 */
data class DeskTree(
    /** Seiten mit Datenbankansicht („Als Vorlesungsübersicht“), nur aus den sichtbaren Zeilen. */
    val dbPages: Set<String>,
    /** Aufklapp-Zustand wie `S.treeOpen` (geräteübergreifend, `uiTreeSet`). */
    val open: Map<String, Boolean>,
    val sidebarRows: List<uniffi.impala_ffi.SidebarRowInfo> = emptyList(),
)

/** Wie `COLLAPSE.isCollapsed` (web/collapse.js): Seiten sind standardmäßig zu, Arbeitsbereiche offen. */
fun DeskTree.isCollapsed(key: String): Boolean = if (key.startsWith("ws:")) open[key] == false else open[key] != true

internal fun readDeskTree(core: ImpalaCore): DeskTree {
    val rows = core.sidebarTreeRows()
    // Nur sichtbare Zeilen abfragen: Je Seite ein Kern-Aufruf wäre bei tausenden Seiten jede Änderung teuer.
    val db = rows.mapNotNull { it.page }
        .filter { it.kind != PageKind.HEFT && core.pageDb(it.id) != null }
        .mapTo(HashSet()) { it.id }
    return DeskTree(db, core.treeOpen(), rows)
}

/**
 * Gezogene Seite ablegen (`movePageRelative`/`movePageInto` in app-sidebar-events.js): davor/danach =
 * Geschwister des Ziels (auch in einem anderen Arbeitsbereich), Mitte = Unterseite, Arbeitsbereich-Kopf =
 * Wurzel dieses Bereichs, freie Fläche (`target == null`) = Wurzel des eigenen Bereichs. Zyklen lehnt der Kern ab.
 */
internal fun dropPage(core: ImpalaCore, moved: PageSummary, target: DeskTreeItem?, zone: DropZone) {
    when (target) {
        null -> core.movePage(moved.id, null, null)
        is DeskTreeItem.Head -> target.workspaceId?.let { ws ->
            if (ws != moved.workspaceId || moved.parentId != null) core.movePageToWorkspace(moved.id, ws)
        }
        is DeskTreeItem.Page -> {
            val t = target.page
            if (zone == DropZone.Into) { core.movePage(moved.id, t.id, null); return }
            // Steht das Ziel nicht bei seiner Elternseite (die liegt im Papierkorb), steht es im Baum an der Wurzel.
            fun siblings(parent: String?) = core.childrenOf(parent, t.workspaceId).filter { it.id != moved.id }
            val parent = t.parentId?.takeIf { p -> siblings(p).any { it.id == t.id } }
            val i = siblings(parent).indexOfFirst { it.id == t.id }
            if (i < 0) return
            if (parent == null && t.workspaceId != moved.workspaceId) core.movePageToWorkspace(moved.id, t.workspaceId)
            core.movePage(moved.id, parent, (if (zone == DropZone.Before) i else i + 1).toUInt())
        }
        is DeskTreeItem.Empty -> core.movePageToWorkspace(moved.id, target.workspaceId)
    }
}

/** Eine sichtbare Zeile im Baum (ausgeklappte Äste aufgelöst). */
sealed interface DeskTreeItem {
    val key: String
    data class Head(val title: String, val collapseKey: String?, val workspaceId: String?) : DeskTreeItem {
        override val key get() = "head:${collapseKey ?: title}"
    }
    data class Page(val page: PageSummary, val depth: Int, val hasKids: Boolean, val section: String) : DeskTreeItem {
        override val key get() = "$section:${page.id}"
    }
    data class Empty(val workspaceId: String) : DeskTreeItem {
        override val key get() = "empty:$workspaceId"
    }
}

/** Baum in Zeilen auflösen; zugeklappt nach [isCollapsed] (Seiten-IDs und `ws:<id>` wie `COLLAPSE` in der PWA). */
/** Baum-Zeilen aus dem Rust-Kern (`sidebarTreeRows`). */
fun DeskTree.items(): List<DeskTreeItem> = sidebarRows.mapNotNull { r ->
    when (r.kind) {
        "head" -> DeskTreeItem.Head(r.title, r.collapseKey, r.workspaceId)
        "page" -> r.page?.let { DeskTreeItem.Page(it, r.depth.toInt(), r.hasKids, r.section) }
        "empty" -> r.workspaceId?.let { DeskTreeItem.Empty(it) }
        else -> null
    }
}
