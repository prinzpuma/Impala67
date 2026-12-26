package org.impala67.app.ui.desk

import org.impala67.app.core.rememberQuery
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.navigation3.runtime.NavKey
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.impala67.app.R
import org.impala67.app.ai.AiChatViewModel
import org.impala67.app.ai.ChatList
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.notes.MovePageDialog
import org.impala67.app.notes.duplicatePage
import org.impala67.app.study.reason
import org.impala67.app.ui.shell.ChatRoute
import org.impala67.app.ui.shell.PageRoute
import org.impala67.app.ui.shell.ShellNav
import org.impala67.app.ui.shell.StudyRoute
import org.impala67.app.ui.shell.TopLevel
import org.impala67.app.ui.shell.isStudy
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.PageSummary
import uniffi.impala_ffi.lectureColumns

/** Bereiche der Leiste oben links (`.topbar-tabs`: `#btnHome`, `#btnChatTab`, `#btnAnki`). */
private val NAV_ITEMS = listOf(
    NavItem(R.drawable.ic_i_home, "Home"),
    NavItem(R.drawable.ic_i_chat, "Chats"),
    NavItem(R.drawable.ic_i_cards, "Karteikarten"),
)

/** Inhalt der Seitenleiste je Symbol der Leiste oben (`renderTopbar`): Seiten, Chats oder Karten. */
enum class SidebarMode { Files, Chats, Cards }

/** Breite der linken Spalte (`--sidebar-w` bei kompakter Dichte, dem PWA-Standard). */
val SidebarWidth = 236.dp

/** Breite bei komfortabler Dichte (`--sidebar-w` in variables.css). */
val SidebarWidthComfortable = 260.dp

/**
 * Linke Spalte der PWA (`#sidebar` in index.html): Icon-Leiste Home · Chats · Karten und Suche, bei „Tabs in
 * Seitenleiste“ die offenen Tabs, darunter Seitenbaum (Favoriten + Arbeitsbereiche), Chat-Verlauf oder
 * Stapelbaum, unten die sekundäre Navigation (`.side-foot`).
 */
@Composable
fun DeskSidebar(store: ImpalaStore, nav: ShellNav, current: NavKey, ai: AiChatViewModel, tabsInSidebar: Boolean, modifier: Modifier = Modifier) {
    val c = Impala.colors
    var mode by rememberSaveable { mutableStateOf(SidebarMode.Files) }
    // Wie `openPage` in tabs.js: Karteikarten zeigen den Stapelbaum, ein Chat-Tab den Chat-Verlauf.
    val shownMode = when {
        mode == SidebarMode.Files && current.isStudy() -> SidebarMode.Cards
        mode == SidebarMode.Files && current is ChatRoute -> SidebarMode.Chats
        else -> mode
    }
    Column(
        modifier.fillMaxHeight().background(c.sidebar).padding(horizontal = 8.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            val selected = when (shownMode) {
                SidebarMode.Files -> 0
                SidebarMode.Chats -> 1
                SidebarMode.Cards -> 2
            }
            DeskNavBar(NAV_ITEMS, selected) { i ->
                when (i) {
                    0 -> { mode = SidebarMode.Files; nav.go(TopLevel.Home) }
                    1 -> mode = SidebarMode.Chats
                    // `#btnAnki`: Karteikarten als Ansicht ohne Tab (wie die Bibliothek).
                    else -> { mode = SidebarMode.Files; nav.open(StudyRoute) }
                }
            }
            Spacer(Modifier.weight(1f))
            DeskNavButton(NavItem(R.drawable.ic_i_search, "Suchen")) { nav.action("search") }
        }
        if (tabsInSidebar) SidebarTabs(store, nav)
        Box(Modifier.weight(1f)) {
            when (shownMode) {
                SidebarMode.Files -> PageTree(store, nav, tabsInSidebar)
                SidebarMode.Chats -> ChatList(ai, onOpenTab = nav::openChatTab)
                SidebarMode.Cards -> DeskDecks(store, nav, current)
            }
        }
        HorizontalDivider(color = c.edgeSoft)
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            FootButton(R.drawable.ic_i_graph, "Wissensgraph") { nav.action("graph") }
            FootButton(R.drawable.ic_i_library, "Bibliothek") { nav.action("library") }
            FootButton(R.drawable.ic_i_trash, "Papierkorb") { nav.action("trash") }
            FootButton(R.drawable.ic_i_sliders, "Einstellungen") { nav.action("settings") }
        }
    }
}

/** „Offene Tabs“ (`.sidebar-tabs-box` in nav.css): umrahmtes Feld oben, Kopf mit „＋“, je Tab Symbol, Titel, ✕; halten und ziehen ordnet um. */
// funktion: shell.tabs-vertikal-baum
@Composable
private fun SidebarTabs(store: ImpalaStore, nav: ShellNav) {
    if (nav.tabs.isEmpty()) return
    val c = Impala.colors
    val info = rememberTabInfo(store)
    val active = nav.currentTab
    val boxShape = RoundedCornerShape(Radius.lg)
    Column(
        Modifier.fillMaxWidth().clip(boxShape).background(c.surfaceSubtle).border(1.dp, c.edgeSoft, boxShape).padding(6.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Row(Modifier.fillMaxWidth().padding(start = Space.s1), verticalAlignment = Alignment.CenterVertically) {
            Text("Offene Tabs", Modifier.weight(1f), color = c.text2, fontSize = TextSize.xs, fontWeight = FontWeight.SemiBold)
            NewTabButton(nav, size = 26)
        }
        ReorderableTabs(nav, horizontal = false) { tab, m ->
            val t = info(tab)
            val on = tab == active
            Row(
                m.fillMaxWidth().heightIn(min = 32.dp).clip(RoundedCornerShape(Radius.sm))
                    .background(if (on) c.accent.copy(alpha = 0.16f) else Color.Transparent)
                    .clickable { nav.openTab(tab) }.padding(start = Space.s2, end = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.s2),
            ) {
                TabIcon(t, on)
                Text(t.title, Modifier.weight(1f), color = if (on) c.text else c.text2, fontSize = TextSize.sm, maxLines = 1, overflow = TextOverflow.Ellipsis)
                SmallButton(R.drawable.ic_i_x, "Tab schließen", size = 24) { nav.closeTab(tab) }
            }
        }
    }
}

@Composable
private fun PageTree(store: ImpalaStore, nav: ShellNav, tabsInSidebar: Boolean) {
    val tree by rememberQuery(store, Touches.any(Touches.pagesMeta, Touches.ui), read = ::readDeskTree)
    var renaming by remember { mutableStateOf<String?>(null) }
    var moving by remember { mutableStateOf<PageSummary?>(null) }
    val drag = remember { TreeDrag() }
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val t = tree
    var optimisticOpen by remember { mutableStateOf<Map<String, Boolean>>(emptyMap()) }
    LaunchedEffect(t) {
        if (t != null && optimisticOpen.isNotEmpty()) {
            optimisticOpen = optimisticOpen.filter { (k, v) -> t.isCollapsed(k) == v }
        }
    }
    fun effectiveCollapsed(key: String): Boolean =
        optimisticOpen[key]?.let { !it } ?: (t?.isCollapsed(key) == true)
    val visibleRows = remember(t, optimisticOpen) {
        val all = t?.items().orEmpty()
        if (optimisticOpen.none { !it.value }) return@remember all
        val out = ArrayList<DeskTreeItem>(all.size)
        var hideHead = false
        var hideDepth: Int? = null
        for (item in all) {
            when (item) {
                is DeskTreeItem.Head -> {
                    hideDepth = null
                    hideHead = item.collapseKey != null && optimisticOpen[item.collapseKey] == false
                    out.add(item)
                }
                is DeskTreeItem.Page -> {
                    if (hideHead) continue
                    val hd = hideDepth
                    if (hd != null) {
                        if (item.depth > hd) continue
                        hideDepth = null
                    }
                    out.add(item)
                    if (optimisticOpen[item.page.id] == false) hideDepth = item.depth
                }
                is DeskTreeItem.Empty -> {
                    hideDepth = null
                    if (!hideHead) out.add(item)
                }
            }
        }
        out
    }
    val byKey = remember(visibleRows) { visibleRows.associateBy { it.key } }
    val currentByKey = rememberUpdatedState(byKey)
    val latestTree = rememberUpdatedState(t)
    val latestOptimistic = rememberUpdatedState(optimisticOpen)
    // Wie `COLLAPSE.toggle`: geht über das Ereignisprotokoll und gilt damit auf allen Geräten.
    fun toggle(key: String) {
        val base = latestTree.value ?: return
        val nextOpen = latestOptimistic.value[key]?.let { !it } ?: base.isCollapsed(key)
        optimisticOpen = latestOptimistic.value + (key to nextOpen)
        scope.launch { store.write { it.setTreeOpen(key, nextOpen) } }
    }
    val actions = remember(store, nav, scope) {
        DeskTreeActions(
            open = { if (it != nav.currentPageId) nav.open(PageRoute(it)) },
            openNewTab = nav::openNewTab,
            addChild = { nav.askNewPage(parentId = it) },
            newPage = { ws -> nav.askNewPage(workspaceId = ws) },
            rename = { renaming = it.id },
            renamed = { p, title ->
                renaming = null
                if (title != null && title != p.title) scope.launch { store.write { it.updatePage(p.id, title, null) } }
            },
            favorite = { p -> scope.launch { store.write { it.setPageFavorite(p.id, !p.favorite) } } },
            template = { p -> scope.launch { store.write { it.setPageTemplate(p.id, !p.isTemplate) } } },
            lectureDb = { p, on -> scope.launch { store.write { it.setPageDb(p.id, if (on) lectureColumns() else null) } } },
            archive = { p -> nav.closeTab(p.id); scope.launch { store.write { it.archivePage(p.id) } } },
            trash = { p -> nav.closeTab(p.id); scope.launch { store.write { it.trashPage(p.id) } } },
            duplicate = { p -> scope.launch { duplicatePage(store, p.id)?.let { nav.open(PageRoute(it)) } } },
            move = { moving = it },
            subjectOf = { id -> withContext(Dispatchers.IO) { store.core.pageSubject(id) } },
            setSubject = { p, subject -> scope.launch { store.write { it.setPageSubject(p.id, subject) } } },
            drop = { p, d ->
                val target = d.row?.let(currentByKey.value::get)
                scope.launch {
                    runCatching { store.write { core -> dropPage(core, p, target, d.zone) } }
                        .onFailure { nav.toast(it.reason()) }
                }
            },
        )
    }
    TreeDragArea(drag, list, Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), state = list) {
            items(visibleRows, key = { it.key }) { item ->
                when (item) {
                    is DeskTreeItem.Head -> DeskTreeHead(item, item.collapseKey?.let(::effectiveCollapsed) == true, drag, { item.collapseKey?.let(::toggle) }, actions.newPage)
                    is DeskTreeItem.Page -> DeskTreePageRow(
                        item, item.page.id == nav.currentPageId, effectiveCollapsed(item.page.id),
                        isDb = t?.dbPages?.contains(item.page.id) == true,
                        renaming = renaming == item.page.id && item.section == "tree",
                        tabOpen = tabsInSidebar && item.page.id in nav.tabs,
                        drag = drag, onToggle = { toggle(item.page.id) }, actions = actions,
                    )
                    is DeskTreeItem.Empty -> Text(
                        "Keine Seiten",
                        Modifier.fillMaxWidth().treeRow(drag, item.key, "", enabled = false, onHold = {}, onDrop = {})
                            .dropMark(drag.zoneOf(item.key)?.let { DropZone.Into }).padding(start = 30.dp, top = Space.s1, bottom = Space.s1),
                        color = Impala.colors.text2, fontSize = TextSize.sm,
                    )
                }
            }
        }
    }
    moving?.let { page -> MovePageDialog(store, page) { moving = null } }
}

/** Knopf der sekundären Navigation (`.side-foot button`). */
@Composable
private fun FootButton(icon: Int, label: String, onClick: () -> Unit) {
    val c = Impala.colors
    Row(
        Modifier.fillMaxWidth().heightIn(min = 40.dp).clip(RoundedCornerShape(Radius.sm)).clickable(onClick = onClick)
            .padding(horizontal = Space.s2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.s2),
    ) {
        Icon(painterResource(icon), null, Modifier.size(15.dp), tint = c.text2)
        Text(label, color = c.text2, fontSize = TextSize.sm)
    }
}
