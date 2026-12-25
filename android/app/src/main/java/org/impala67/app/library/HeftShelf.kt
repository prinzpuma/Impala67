package org.impala67.app.library

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.layout
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.offset
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.notes.formatDate
import org.impala67.app.notes.pageTitle
import org.impala67.app.ui.desk.AiButtonSpace
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.HeftFolder
import uniffi.impala_ffi.PageSummary

/** GoodNotes-Regal mit dezenten Brettern, GoodNotes-6-Ordnern, matten Covern und Deko (`web/css/shelf.css`). */
@Composable
internal fun HeftShelfContent(
    vm: LibraryViewModel,
    shelf: ShelfLoaded?,
    query: String,
    folderId: String?,
    compact: Boolean,
    onOpenPage: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    var folderMenu by remember { mutableStateOf<HeftFolder?>(null) }
    var options by remember { mutableStateOf<PageSummary?>(null) }

    BoxWithConstraints(modifier.fillMaxSize()) {
        val m = remember(maxWidth, compact) { ShelfMetrics(maxWidth.value, compact) }
        val bleed = if (m.narrow) 8.dp else 14.dp
        if (shelf != null && shelf.entries.isEmpty()) {
            EmptyShelf(searching = query.isNotBlank(), inFolder = folderId != null, bleed = bleed)
        } else if (shelf != null) {
            val rows = remember(shelf, m) { shelf.entries.chunked(m.columns) }
            val books = shelf.entries.size % 2 == 0
            val decoFits = rows.last().size < m.columns
            // Faul: Sonst lädt das Regal beim Öffnen die Cover aller Hefte auf einmal.
            LazyColumn(
                Modifier.fillMaxSize(),
                contentPadding = PaddingValues(top = Space.s2, bottom = AiButtonSpace),
                verticalArrangement = Arrangement.spacedBy(m.rowGap),
            ) {
                itemsIndexed(rows) { idx, row ->
                    ShelfRow(
                        store = vm.store,
                        entries = row,
                        m = m,
                        bleed = bleed,
                        compact = compact,
                        deco = if (!m.narrow && decoFits && idx == rows.lastIndex) books else null,
                        onOpenFolder = vm::openFolder,
                        onFolderMenu = { folderMenu = it },
                        onOpenPage = onOpenPage,
                        onOptions = { options = it },
                    )
                }
                if (!m.narrow && !decoFits) {
                    item {
                        ShelfRow(
                            store = vm.store,
                            entries = emptyList(),
                            m = m,
                            bleed = bleed,
                            compact = compact,
                            deco = books,
                            onOpenFolder = vm::openFolder,
                            onFolderMenu = { folderMenu = it },
                            onOpenPage = onOpenPage,
                            onOptions = { options = it },
                        )
                    }
                }
            }
        }
    }

    folderMenu?.let { f -> FolderDialog(f, { folderMenu = null }) { vm.deleteFolder(f.id); folderMenu = null } }
    options?.let { p -> HeftOptionsDialog(p, vm, shelf?.rootFolders.orEmpty()) { options = null } }
}

@Composable
private fun ShelfRow(
    store: ImpalaStore,
    entries: List<ShelfEntry>,
    m: ShelfMetrics,
    bleed: Dp,
    compact: Boolean,
    deco: Boolean?,
    onOpenFolder: (String?) -> Unit,
    onFolderMenu: (HeftFolder) -> Unit,
    onOpenPage: (String) -> Unit,
    onOptions: (PageSummary) -> Unit,
) {
    Box(Modifier.fillMaxWidth().heightIn(min = m.row)) {
        ShelfBoard(Modifier.bleedHorizontal(bleed).offset(y = m.book))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(m.gap), verticalAlignment = Alignment.Top) {
            entries.forEach { entry ->
                Box(Modifier.width(m.cell)) {
                    when (entry) {
                        is ShelfEntry.Folder -> FolderCell(entry.folder, entry.count, m, { onOpenFolder(entry.folder.id) }, { onFolderMenu(entry.folder) })
                        is ShelfEntry.Heft -> HeftCell(store, entry.page, m, compact, { onOpenPage(entry.page.id) }, { onOptions(entry.page) })
                    }
                }
            }
            if (deco != null) {
                Spacer(Modifier.weight(1f))
                Box(Modifier.width(m.cell).height(m.book), contentAlignment = Alignment.BottomCenter) {
                    ShelfDeco(books = deco, Modifier.size(width = 92.dp, height = 115.dp))
                }
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun HeftCell(
    store: ImpalaStore,
    page: PageSummary,
    m: ShelfMetrics,
    compact: Boolean,
    onOpen: () -> Unit,
    onOptions: () -> Unit,
) {
    val c = Impala.colors
    val btnShape = RoundedCornerShape(if (compact) 0.dp else Radius.sm)
    Column(Modifier.fillMaxWidth().combinedClickable(onClick = onOpen, onLongClick = onOptions)) {
        Box(Modifier.fillMaxWidth().height(m.book)) {
            NotebookCover(store, page, m.book, Modifier.fillMaxWidth())
            if (page.favorite) {
                Text("★", Modifier.align(Alignment.TopEnd).padding(top = 6.dp, end = 10.dp), color = c.warn, fontSize = TextSize.xs)
            }
            Box(
                Modifier.align(Alignment.BottomEnd).padding(5.dp).size(28.dp).clip(btnShape)
                    .background(ShelfColors.glass).clickable(onClick = onOptions),
                contentAlignment = Alignment.Center,
            ) {
                Icon(painterResource(R.drawable.ic_i_dots), "Heftoptionen", Modifier.size(15.dp), tint = Color.White)
            }
        }
        Text(
            pageTitle(page),
            Modifier.padding(top = ShelfColors.ledge + 10.dp),
            color = c.text,
            fontSize = TextSize.base,
            fontWeight = FontWeight.SemiBold,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            formatDate(page.updated),
            Modifier.padding(top = 3.dp),
            color = c.text2.copy(alpha = 0.70f),
            fontSize = TextSize.xs,
            maxLines = 1,
            style = TextStyle(fontFeatureSettings = "tnum"),
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun FolderCell(folder: HeftFolder, count: Int, m: ShelfMetrics, onOpen: () -> Unit, onMenu: () -> Unit) {
    val c = Impala.colors
    Column(Modifier.fillMaxWidth().combinedClickable(onClick = onOpen, onLongClick = onMenu)) {
        FolderVisual(
            folderTone(folder.id.ifEmpty { folder.title }),
            Modifier.fillMaxWidth().padding(top = (m.book - m.folder).coerceAtLeast(0.dp)).height(m.folder),
        )
        Row(Modifier.padding(top = ShelfColors.ledge + 12.dp), verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Text(folder.title, color = c.text, fontSize = TextSize.base, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    "$count ${if (count == 1) "Objekt" else "Objekte"}",
                    Modifier.padding(top = 3.dp),
                    color = c.text2.copy(alpha = 0.70f),
                    fontSize = TextSize.xs,
                )
            }
            Box(Modifier.size(28.dp).clickable(onClick = onMenu), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.ic_i_dots), "Ordneroptionen", Modifier.size(15.dp), tint = c.text2)
            }
        }
    }
}

@Composable
private fun EmptyShelf(searching: Boolean, inFolder: Boolean, bleed: Dp) {
    Column(Modifier.fillMaxWidth().padding(top = 70.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(34.dp)) {
        Text(
            when {
                searching -> "Keine Treffer"
                inFolder -> "Dieser Ordner ist leer."
                else -> "Noch keine Hefte oder Ordner."
            },
            color = Impala.colors.text2,
            fontSize = TextSize.base,
            textAlign = TextAlign.Center,
        )
        ShelfBoard(Modifier.bleedHorizontal(bleed))
    }
}

/** Pfad-Brotkrumen im GoodNotes-Regal: Dokumente / Ordner / Unterordner. */
@Composable
internal fun ShelfCrumbs(query: String, path: List<HeftFolder>, folderId: String?, onSelect: (String?) -> Unit) {
    val c = Impala.colors
    Row(
        Modifier.horizontalScroll(rememberScrollState()),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.s1_5),
    ) {
        if (query.isNotBlank()) {
            Text("Suche", color = c.text, fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold)
        } else {
            Text(
                "Dokumente",
                Modifier.clickable { onSelect(null) },
                color = if (path.isEmpty()) c.text else c.text2,
                fontSize = TextSize.sm,
                fontWeight = if (path.isEmpty()) FontWeight.SemiBold else FontWeight.Normal,
            )
            path.forEach { f ->
                Text("/", color = c.text2.copy(alpha = 0.4f), fontSize = TextSize.sm)
                Text(
                    f.title,
                    Modifier.clickable { onSelect(f.id) },
                    color = if (f.id == folderId) c.text else c.text2,
                    fontSize = TextSize.sm,
                    fontWeight = if (f.id == folderId) FontWeight.SemiBold else FontWeight.Normal,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** Lässt das Regalbrett links und rechts um [extra] über die Spalte hinausragen. */
private fun Modifier.bleedHorizontal(extra: Dp): Modifier = layout { measurable, constraints ->
    val px = extra.roundToPx()
    val placeable = measurable.measure(constraints.offset(horizontal = px * 2))
    layout(placeable.width - px * 2, placeable.height) {
        placeable.place(-px, 0)
    }
}
