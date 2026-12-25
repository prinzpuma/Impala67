package org.impala67.app.library

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.notes.EmptyState
import org.impala67.app.notes.formatDate
import org.impala67.app.notes.ownEmoji
import org.impala67.app.notes.pageIconRes
import org.impala67.app.notes.pageIconTint
import org.impala67.app.notes.pageTitle
import org.impala67.app.ui.desk.AiButtonSpace
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.PageKind
import uniffi.impala_ffi.PageSummary

/** Offener Seitenbaum für Notion und Archiv ohne Box-in-Box (`web/css/library.css` § 3). */
@Composable
internal fun NotionTreeContent(
    vm: LibraryViewModel,
    data: NotionLoaded?,
    narrow: Boolean,
    compact: Boolean,
    onOpen: (PageSummary) -> Unit,
    onOpenRaw: (String) -> Unit,
) {
    if (data != null && data.sections.isEmpty()) {
        EmptyState("Keine Seiten für diesen Filter")
        return
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = AiButtonSpace)) {
        // Jede Zeile ein eigener Eintrag: Als ein Eintrag je Arbeitsbereich baute die Liste sofort alle Seiten auf.
        data?.sections.orEmpty().forEachIndexed { idx, sec ->
            val meta = buildString {
                append("${sec.pageCount} ${if (sec.pageCount == 1) "Seite" else "Seiten"}")
                if (sec.heftCount > 0) append(" · ${sec.heftCount} ${if (sec.heftCount == 1) "Heft" else "Hefte"}")
            }
            item(key = "ws:${sec.workspace.id}", contentType = "kopf") {
                Box(Modifier.fillMaxWidth().padding(top = if (idx == 0) 0.dp else 28.dp)) { TreeSectionHeader(sec.workspace.name, meta) }
            }
            itemsIndexed(sec.rows, key = { _, row -> row.page.id }, contentType = { _, _ -> "zeile" }) { rIdx, row ->
                TreeLine(vm, row, narrow, compact, isLast = rIdx == sec.rows.lastIndex, onOpen = onOpen, onOpenRaw = onOpenRaw)
            }
        }
    }
}

@Composable
internal fun ArchiveListContent(
    vm: LibraryViewModel,
    data: ArchiveLoaded?,
    narrow: Boolean,
    compact: Boolean,
    onOpen: (PageSummary) -> Unit,
) {
    val c = Impala.colors
    val shown = data?.shown.orEmpty()
    if (data != null && data.all == 0) {
        EmptyState("Das Archiv ist leer. Archivierte Hefte und Seiten erscheinen hier und können jederzeit wiederhergestellt werden.")
        return
    }
    if (data != null && shown.isEmpty()) {
        EmptyState("Keine Treffer für diese Suche im Archiv.")
        return
    }
    val rowShape = RoundedCornerShape(if (compact) 0.dp else Radius.md)
    val btnShape = RoundedCornerShape(if (compact) 0.dp else Radius.sm)
    val meta = data?.let { "${it.all} ${if (it.all == 1) "Eintrag" else "Einträge"}" }.orEmpty()

    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = AiButtonSpace)) {
        item { TreeSectionHeader("Archiv", meta) }
        itemsIndexed(shown, key = { _, p -> p.id }) { idx, p ->
            val (leadEmoji, cleanTitle) = remember(p.id, p.title, p.icon, p.coverImg) { splitTreeIconTitle(p) }
            Column(Modifier.fillMaxWidth()) {
                Row(
                    Modifier.fillMaxWidth().heightIn(min = if (compact) 40.dp else 46.dp).clip(rowShape)
                        .clickable { onOpen(p) }
                        .padding(horizontal = 12.dp, vertical = Space.s1_5),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Space.s3),
                ) {
                    LibGlyph(vm.store, p, leadEmoji, compact)
                    Text(cleanTitle, Modifier.weight(1f), color = c.text, fontSize = TextSize.base, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (!narrow) {
                        if (p.kind == PageKind.HEFT) HeftKindBadge(compact)
                        Text(
                            "archiviert ${formatDate(p.updated)}",
                            color = c.text2.copy(alpha = 0.78f),
                            fontSize = TextSize.xs,
                            style = TextStyle(fontFeatureSettings = "tnum"),
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(Space.s1), verticalAlignment = Alignment.CenterVertically) {
                        Row(
                            Modifier.height(30.dp).clip(btnShape).background(c.surface)
                                .clickable { vm.archive(p.id, archived = true) }
                                .padding(horizontal = if (narrow) 8.dp else 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Icon(painterResource(R.drawable.ic_i_undo), "Wiederherstellen", Modifier.size(13.dp), tint = c.text)
                            if (!narrow) Text("Wiederherstellen", color = c.text, fontSize = TextSize.xs, fontWeight = FontWeight.Medium)
                        }
                        Box(
                            Modifier.size(30.dp).clip(btnShape).background(c.surface).clickable { vm.trash(p.id) },
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(painterResource(R.drawable.ic_i_trash), "In Papierkorb", Modifier.size(14.dp), tint = c.danger)
                        }
                    }
                }
                if (idx != shown.lastIndex) HorizontalDivider(thickness = 1.dp, color = c.surfaceSubtle)
            }
        }
    }
}

@Composable
private fun TreeSectionHeader(title: String, meta: String) {
    val c = Impala.colors
    Row(
        Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(title, color = c.text2, fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (meta.isNotEmpty()) {
            Text(meta, color = c.text2.copy(alpha = 0.72f), fontSize = TextSize.xs, fontWeight = FontWeight.Medium, style = TextStyle(fontFeatureSettings = "tnum"))
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun TreeLine(
    vm: LibraryViewModel,
    row: TreeRow,
    narrow: Boolean,
    compact: Boolean,
    isLast: Boolean,
    onOpen: (PageSummary) -> Unit,
    onOpenRaw: (String) -> Unit,
) {
    val p = row.page; val c = Impala.colors; var menu by remember { mutableStateOf(false) }
    val (leadEmoji, cleanTitle) = remember(p.id, p.title, p.icon, p.coverImg) { splitTreeIconTitle(p) }
    val rowShape = RoundedCornerShape(if (compact) 0.dp else Radius.md)

    Column(Modifier.fillMaxWidth()) {
        Box {
            Row(
                Modifier.fillMaxWidth().heightIn(min = if (compact) 40.dp else 46.dp).clip(rowShape)
                    .combinedClickable(onClick = { onOpen(p) }, onLongClick = { menu = true })
                    .padding(start = (10 + row.depth * 26).dp, end = 14.dp, top = Space.s1_5, bottom = Space.s1_5),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.s3),
            ) {
                if (row.hasKids) {
                    Box(Modifier.size(20.dp).clickable { vm.toggleTreeOpen(row) }, contentAlignment = Alignment.Center) {
                        Icon(
                            painterResource(R.drawable.ic_i_chevron_right),
                            null,
                            Modifier.size(13.dp).rotate(if (row.collapsed) 0f else 90f),
                            tint = c.text2.copy(alpha = 0.65f),
                        )
                    }
                } else {
                    Spacer(Modifier.width(20.dp))
                }
                LibGlyph(vm.store, p, leadEmoji, compact, row.hasKids)
                Text(
                    cleanTitle,
                    Modifier.weight(1f),
                    color = c.text,
                    fontSize = TextSize.base,
                    fontWeight = if (row.depth == 0) FontWeight.SemiBold else FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    if (p.kind == PageKind.HEFT && !narrow) HeftKindBadge(compact)
                    Text(
                        formatDate(p.updated),
                        Modifier.widthIn(min = 60.dp),
                        color = c.text2.copy(alpha = 0.78f),
                        fontSize = TextSize.xs,
                        textAlign = TextAlign.End,
                        style = TextStyle(fontFeatureSettings = "tnum"),
                    )
                }
            }
            DropdownMenu(menu, { menu = false }) {
                DropdownMenuItem(text = { Text(if (p.pdfId != null) "PDF öffnen" else "Öffnen") }, onClick = { menu = false; onOpen(p) })
                if (p.pdfId != null) DropdownMenuItem(text = { Text("Als Seite öffnen") }, onClick = { menu = false; onOpenRaw(p.id) })
                DropdownMenuItem(text = { Text(if (p.favorite) "Favorit entfernen" else "Zu Favoriten") }, onClick = { menu = false; vm.toggleFavorite(p) })
                DropdownMenuItem(text = { Text("Archivieren") }, onClick = { menu = false; vm.archive(p.id, archived = false) })
                DropdownMenuItem(text = { Text("In Papierkorb", color = c.danger) }, onClick = { menu = false; vm.trash(p.id) })
            }
        }
        if (!isLast) HorizontalDivider(thickness = 1.dp, color = c.surfaceSubtle)
    }
}

@Composable
private fun HeftKindBadge(compact: Boolean) {
    val c = Impala.colors
    Text(
        "Heft",
        Modifier.clip(if (compact) RoundedCornerShape(0.dp) else CircleShape)
            .background(c.accent.copy(alpha = 0.14f))
            .padding(horizontal = 9.dp, vertical = 2.dp),
        color = c.accent,
        fontSize = TextSize.xs2,
        fontWeight = FontWeight.SemiBold,
    )
}

@Composable
private fun LibGlyph(store: ImpalaStore, p: PageSummary, leadEmoji: String?, compact: Boolean, hasKids: Boolean = false) {
    val c = Impala.colors
    val img = p.coverImg
    val emoji = ownEmoji(p) ?: leadEmoji
    val isHeft = p.kind == PageKind.HEFT
    val shape = RoundedCornerShape(if (compact) 0.dp else Radius.sm)
    Box(
        Modifier.size(30.dp).clip(shape)
            .background(if (isHeft) c.accent.copy(alpha = 0.14f) else c.surfaceSubtle)
            .then(if (img != null) Modifier.border(1.dp, Color.Black.copy(alpha = 0.10f), shape) else Modifier),
        contentAlignment = Alignment.Center,
    ) {
        when {
            img != null -> CoverImage(store, img, Modifier.fillMaxSize())
            emoji != null -> Text(emoji, fontSize = TextSize.md)
            else -> Icon(painterResource(pageIconRes(p, hasKids = hasKids)), null, Modifier.size(15.dp), tint = pageIconTint(p, c, fallback = if (isHeft) c.accent else c.text2))
        }
    }
}

/** Zieht ein führendes Emoji im Seitentitel ins Icon (wie `splitTreeIconTitle` in `web/library.js`). */
private fun splitTreeIconTitle(p: PageSummary): Pair<String?, String> {
    val raw = pageTitle(p)
    if (p.coverImg != null || ownEmoji(p) != null) return null to raw
    val m = LEADING_EMOJI_RE.matchEntire(raw) ?: return null to raw
    return m.groupValues[1] to m.groupValues[2]
}

// Nur eine Wiederholung: Verschachtelt rechnete die Suche bei Titeln aus vielen Emojis ohne Leerzeichen endlos.
private val LEADING_EMOJI_RE = Regex("^([\\p{So}\\p{Cs}][\\uFE0F\\u200D\\p{So}\\p{Cs}]*)\\s+(.+)$")
