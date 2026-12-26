package org.impala67.app.ai

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import org.json.JSONArray
import org.json.JSONObject
import uniffi.impala_ffi.DiffRow
import uniffi.impala_ffi.conflictDiffRows

/**
 * Strukturierte Sicht auf den Rückgängig-Satz (`undo` in `extraJson`, Format `impala-tools/src/undo.rs`)
 * sowie auf ältere Einzelseiten-Karten (`before`/`after`/`pageId`/`created`).
 */
internal data class ChatChangeSet(
    val pages: List<PageChange>,
    val cards: List<ItemChange>,
    val decks: List<ItemChange>,
    val heftDocs: List<ItemChange>,
    val folders: List<ItemChange>,
    val deckConfChanged: Boolean,
) {
    enum class ChangeKind(val label: String) {
        CREATED("Neu"),
        UPDATED("Geändert"),
        DELETED("Gelöscht"),
    }

    data class PageChange(
        val id: String,
        val title: String,
        val kind: ChangeKind,
        val badgeLabel: String,
        val notes: List<String>,
        val beforeContent: String,
        val afterContent: String,
    ) {
        val hasContentChange: Boolean get() = beforeContent != afterContent
    }

    data class ItemChange(
        val id: String,
        val label: String,
        val detail: String?,
        val kind: ChangeKind,
        val badgeLabel: String,
    )

    data class Counts(val created: Int, val updated: Int, val deleted: Int)

    val counts: Counts
        get() {
            var created = 0
            var updated = if (deckConfChanged) 1 else 0
            var deleted = 0
            fun tally(kind: ChangeKind) {
                when (kind) {
                    ChangeKind.CREATED -> created += 1
                    ChangeKind.UPDATED -> updated += 1
                    ChangeKind.DELETED -> deleted += 1
                }
            }
            pages.forEach { tally(it.kind) }
            cards.forEach { tally(it.kind) }
            decks.forEach { tally(it.kind) }
            heftDocs.forEach { tally(it.kind) }
            folders.forEach { tally(it.kind) }
            return Counts(created, updated, deleted)
        }

    val hasContentDiff: Boolean get() = pages.any { it.hasContentChange }

    val isEmpty: Boolean
        get() = pages.isEmpty() && cards.isEmpty() && decks.isEmpty() &&
            heftDocs.isEmpty() && folders.isEmpty() && !deckConfChanged

    companion object {
        fun parse(extraJson: String): ChatChangeSet? {
            if (extraJson.length <= 2) return null
            val extra = runCatching { JSONObject(extraJson) }.getOrNull() ?: return null

            extra.optJSONObject("undo")?.let { undo ->
                val pages = parsePages(undo.optJSONArray("pages").objects())
                val pageTitles = pages.associate { it.id to it.title }
                val set = ChatChangeSet(
                    pages = pages,
                    cards = parseCards(undo.optJSONArray("cards").objects()),
                    decks = parseDecks(undo.optJSONArray("decks").objects()),
                    heftDocs = parseHeftDocs(undo.optJSONArray("heftDocs").objects(), pageTitles),
                    folders = parseFolders(undo.optJSONArray("gnFolders").objects()),
                    deckConfChanged = undo.optJSONObject("deckConf") != null,
                )
                return set.takeUnless { it.isEmpty }
            }

            // Älteres Einzelseiten-Format (`before`/`after`/`pageId`/`pageTitle`/`created`).
            val before = extra.optJSONObject("before")
            val after = extra.optJSONObject("after")
            if (before == null && after == null) return null
            val id = extra.str("pageId") ?: "legacy-page"
            val title = nonEmpty(after.str("title"))
                ?: nonEmpty(extra.str("pageTitle"))
                ?: nonEmpty(before.str("title"))
                ?: "Unbenannte Seite"
            val created = extra.bool("created") || before == null
            val kind = when {
                created -> ChangeKind.CREATED
                after == null -> ChangeKind.DELETED
                else -> ChangeKind.UPDATED
            }
            val page = PageChange(
                id = id,
                title = title,
                kind = kind,
                badgeLabel = kind.label,
                notes = emptyList(),
                beforeContent = before.str("content").orEmpty(),
                afterContent = after.str("content").orEmpty(),
            )
            return ChatChangeSet(
                pages = listOf(page),
                cards = emptyList(),
                decks = emptyList(),
                heftDocs = emptyList(),
                folders = emptyList(),
                deckConfChanged = false,
            )
        }

        private fun parsePages(raw: List<JSONObject>): List<PageChange> =
            raw.mapIndexed { idx, entry ->
                val id = entry.str("id") ?: "page-$idx"
                val before = entry.optJSONObject("before")
                val after = entry.optJSONObject("after")
                val bTitle = before.str("title").orEmpty()
                val aTitle = after.str("title").orEmpty()
                val title = nonEmpty(aTitle) ?: nonEmpty(bTitle) ?: "Unbenannte Seite"
                val notes = ArrayList<String>()
                val kind: ChangeKind
                val badge: String

                if (before == null && after != null) {
                    kind = ChangeKind.CREATED
                    badge = "Neu"
                } else if (before != null && after == null) {
                    kind = ChangeKind.DELETED
                    badge = "Gelöscht"
                } else {
                    val wasTrashed = before.bool("trashed")
                    val isTrashed = after.bool("trashed")
                    val wasArchived = before.bool("archived")
                    val isArchived = after.bool("archived")
                    if (!wasTrashed && isTrashed) {
                        kind = ChangeKind.DELETED
                        badge = "Papierkorb"
                        notes.add("In den Papierkorb verschoben")
                    } else {
                        kind = ChangeKind.UPDATED
                        badge = "Geändert"
                        if (wasTrashed && !isTrashed) notes.add("Aus dem Papierkorb wiederhergestellt")
                    }
                    if (!wasArchived && isArchived) {
                        notes.add("Archiviert")
                    } else if (wasArchived && !isArchived) {
                        notes.add("Aus dem Archiv geholt")
                    }
                    if (bTitle != aTitle) {
                        notes.add(if (bTitle.isEmpty()) "Titel gesetzt" else "Titel: „$bTitle“ → „$aTitle“")
                    }
                    if (before.str("parentId").orEmpty() != after.str("parentId").orEmpty()) {
                        notes.add("Verschoben")
                    }
                    if (before.str("gnFolderId").orEmpty() != after.str("gnFolderId").orEmpty()) {
                        notes.add("Heft-Ordner geändert")
                    }
                }

                PageChange(
                    id = id,
                    title = title,
                    kind = kind,
                    badgeLabel = badge,
                    notes = notes,
                    beforeContent = before.str("content").orEmpty(),
                    afterContent = after.str("content").orEmpty(),
                )
            }

        private fun parseCards(raw: List<JSONObject>): List<ItemChange> =
            raw.mapIndexed { idx, entry ->
                val id = entry.str("id") ?: "card-$idx"
                val before = entry.optJSONObject("before")
                val after = entry.optJSONObject("after")
                val front = nonEmpty(after.str("front")) ?: nonEmpty(before.str("front")).orEmpty()
                val label = front.lineSequence()
                    .map(String::trim)
                    .firstOrNull(String::isNotEmpty)
                    ?: "Karteikarte"
                val deck = nonEmpty(after.str("deck")) ?: nonEmpty(before.str("deck"))
                val parts = ArrayList<String>()
                if (deck != null) parts.add(deck)

                val kind: ChangeKind
                val badge: String
                if (before == null && after != null) {
                    kind = ChangeKind.CREATED
                    badge = "Neu"
                } else if (before != null && after == null) {
                    kind = ChangeKind.DELETED
                    badge = "Gelöscht"
                } else {
                    val wasTrashed = before.bool("trashed")
                    val isTrashed = after.bool("trashed")
                    if (!wasTrashed && isTrashed) {
                        kind = ChangeKind.DELETED
                        badge = "Papierkorb"
                        parts.add("In den Papierkorb verschoben")
                    } else {
                        kind = ChangeKind.UPDATED
                        badge = "Geändert"
                        if (wasTrashed && !isTrashed) parts.add("Wiederhergestellt")
                        val changed = ArrayList<String>()
                        if (before.str("front").orEmpty() != after.str("front").orEmpty()) changed.add("Vorderseite")
                        if (before.str("back").orEmpty() != after.str("back").orEmpty()) changed.add("Rückseite")
                        if (before.str("deck").orEmpty() != after.str("deck").orEmpty()) changed.add("Stapel")
                        val wasSusp = before.bool("suspended")
                        val isSusp = after.bool("suspended")
                        if (!wasSusp && isSusp) {
                            changed.add("Ausgesetzt")
                        } else if (wasSusp && !isSusp) {
                            changed.add("Aktiviert")
                        }
                        if (changed.isNotEmpty()) parts.add(changed.joinToString(", "))
                    }
                }
                ItemChange(
                    id = id,
                    label = label,
                    detail = parts.takeIf { it.isNotEmpty() }?.joinToString(" · "),
                    kind = kind,
                    badgeLabel = badge,
                )
            }

        private fun parseDecks(raw: List<JSONObject>): List<ItemChange> =
            raw.mapIndexed { idx, entry ->
                val id = entry.str("id") ?: "deck-$idx"
                val before = entry.optJSONObject("before")
                val after = entry.optJSONObject("after")
                val label = nonEmpty(after.str("name")) ?: nonEmpty(before.str("name")) ?: id
                val notes = ArrayList<String>()
                val kind: ChangeKind
                val badge: String
                if (before == null && after != null) {
                    kind = ChangeKind.CREATED
                    badge = "Neu"
                } else if (before != null && after == null) {
                    kind = ChangeKind.DELETED
                    badge = "Gelöscht"
                } else {
                    val wasTrashed = before.bool("trashed")
                    val isTrashed = after.bool("trashed")
                    if (!wasTrashed && isTrashed) {
                        kind = ChangeKind.DELETED
                        badge = "Papierkorb"
                        notes.add("In den Papierkorb verschoben")
                    } else {
                        kind = ChangeKind.UPDATED
                        badge = "Geändert"
                        if (wasTrashed && !isTrashed) notes.add("Wiederhergestellt")
                        if (before.num("order") != after.num("order")) notes.add("Reihenfolge geändert")
                    }
                }
                ItemChange(
                    id = id,
                    label = label,
                    detail = notes.takeIf { it.isNotEmpty() }?.joinToString(" · "),
                    kind = kind,
                    badgeLabel = badge,
                )
            }

        private fun parseHeftDocs(raw: List<JSONObject>, pageTitles: Map<String, String>): List<ItemChange> =
            raw.mapIndexed { idx, entry ->
                val id = entry.str("id") ?: "heft-$idx"
                val before = entry.optJSONObject("before")
                val after = entry.optJSONObject("after")
                val bCount = before?.optJSONArray("pages")?.length() ?: 0
                val aCount = after?.optJSONArray("pages")?.length() ?: 0
                val kind = when {
                    before == null -> ChangeKind.CREATED
                    after == null -> ChangeKind.DELETED
                    else -> ChangeKind.UPDATED
                }
                val detail = if (bCount != aCount) "Seiten: $bCount → $aCount" else "Handschrift-Seiten geändert"
                ItemChange(
                    id = id,
                    label = pageTitles[id] ?: "Heft",
                    detail = detail,
                    kind = kind,
                    badgeLabel = kind.label,
                )
            }

        private fun parseFolders(raw: List<JSONObject>): List<ItemChange> =
            raw.mapIndexed { idx, entry ->
                val id = entry.str("id") ?: "folder-$idx"
                val before = entry.optJSONObject("before")
                val after = entry.optJSONObject("after")
                val bTitle = before.str("title").orEmpty()
                val aTitle = after.str("title").orEmpty()
                val label = nonEmpty(aTitle) ?: nonEmpty(bTitle) ?: "Ordner"
                val kind = when {
                    before == null -> ChangeKind.CREATED
                    after == null -> ChangeKind.DELETED
                    else -> ChangeKind.UPDATED
                }
                val notes = ArrayList<String>()
                if (before != null && after != null) {
                    if (bTitle != aTitle && bTitle.isNotEmpty()) notes.add("Vorher: „$bTitle“")
                    if (before.str("parentId").orEmpty() != after.str("parentId").orEmpty()) notes.add("Verschoben")
                    if (before.num("order") != after.num("order")) notes.add("Reihenfolge geändert")
                }
                ItemChange(
                    id = id,
                    label = label,
                    detail = notes.takeIf { it.isNotEmpty() }?.joinToString(" · "),
                    kind = kind,
                    badgeLabel = kind.label,
                )
            }

        private fun JSONArray?.objects(): List<JSONObject> {
            if (this == null) return emptyList()
            return buildList(length()) {
                for (i in 0 until length()) {
                    optJSONObject(i)?.let(::add)
                }
            }
        }

        private fun JSONObject?.str(key: String): String? {
            if (this == null || isNull(key)) return null
            return opt(key) as? String
        }

        private fun JSONObject?.bool(key: String): Boolean =
            this != null && !isNull(key) && optBoolean(key, false)

        private fun JSONObject?.num(key: String): Double? {
            if (this == null || isNull(key)) return null
            val v = opt(key)
            return if (v is Number) v.toDouble() else null
        }

        private fun nonEmpty(value: String?): String? =
            value?.trim()?.takeIf { it.isNotEmpty() }
    }
}

@Composable
private fun ChatChangeSet.ChangeKind.color(): Color = when (this) {
    ChatChangeSet.ChangeKind.CREATED -> Impala.colors.success
    ChatChangeSet.ChangeKind.UPDATED -> Impala.colors.accent
    ChatChangeSet.ChangeKind.DELETED -> Impala.colors.danger
}

private sealed class UnifiedDiffLine {
    abstract val id: Int

    data class Added(override val id: Int, val text: String) : UnifiedDiffLine()
    data class Removed(override val id: Int, val text: String) : UnifiedDiffLine()
    data class Same(override val id: Int, val text: String) : UnifiedDiffLine()
    data class Gap(override val id: Int, val count: ULong) : UnifiedDiffLine()
}

private sealed class DiffResult {
    data class Lines(val lines: List<UnifiedDiffLine>) : DiffResult()
    data object TooLarge : DiffResult()

    companion object {
        fun compute(before: String, after: String): DiffResult {
            if (before.isEmpty() && after.isNotEmpty()) {
                return Lines(after.split('\n').mapIndexed { idx, line -> UnifiedDiffLine.Added(idx, line) })
            }
            if (before.isNotEmpty() && after.isEmpty()) {
                return Lines(before.split('\n').mapIndexed { idx, line -> UnifiedDiffLine.Removed(idx, line) })
            }
            val rows = conflictDiffRows(before, after) ?: return TooLarge
            val out = ArrayList<UnifiedDiffLine>(rows.size)
            val dels = ArrayList<String>()
            val adds = ArrayList<String>()
            var nextId = 0

            fun flush() {
                for (text in dels) {
                    out.add(UnifiedDiffLine.Removed(nextId++, text))
                }
                for (text in adds) {
                    out.add(UnifiedDiffLine.Added(nextId++, text))
                }
                dels.clear()
                adds.clear()
            }

            for (row in rows) {
                when (row) {
                    is DiffRow.Line -> {
                        if (row.changed) {
                            row.left?.let(dels::add)
                            row.right?.let(adds::add)
                        } else {
                            flush()
                            out.add(UnifiedDiffLine.Same(nextId++, row.right ?: row.left.orEmpty()))
                        }
                    }
                    is DiffRow.Gap -> {
                        flush()
                        out.add(UnifiedDiffLine.Gap(nextId++, row.count))
                    }
                }
            }
            flush()
            return Lines(out)
        }
    }
}

private val DIFF_MONO = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 12.5.sp, lineHeight = 18.sp)

// funktion: lernen.aenderungskarte
/** Dialog mit Zusammenfassung und Zeilen-Diff einer KI-Änderungskarte (`openChangePreview` / `diffLines`). */
@Composable
internal fun ChatDiffDialog(
    title: String,
    changes: ChatChangeSet,
    undone: Boolean,
    canUndo: Boolean,
    onUndo: () -> Unit,
    onDismiss: () -> Unit,
) {
    val c = Impala.colors
    var diffs by remember(changes) { mutableStateOf<Map<String, DiffResult>?>(null) }

    LaunchedEffect(changes) {
        val pages = changes.pages.filter { it.hasContentChange }
        diffs = if (pages.isEmpty()) {
            emptyMap()
        } else {
            withContext(Dispatchers.Default) {
                pages.associate { page -> page.id to DiffResult.compute(page.beforeContent, page.afterContent) }
            }
        }
    }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = Space.s3, vertical = Space.s5)
                .widthIn(max = 720.dp)
                .heightIn(max = 820.dp)
                .clip(RoundedCornerShape(Radius.lg))
                .background(c.panel)
                .border(1.dp, c.edgeSoft, RoundedCornerShape(Radius.lg)),
        ) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = Space.s2, vertical = Space.s1),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TextButton(onClick = onDismiss) {
                    Text("Schließen", fontSize = TextSize.sm, maxLines = 1)
                }
                Text(
                    "Änderungen",
                    Modifier.weight(1f),
                    color = c.text,
                    fontSize = TextSize.md,
                    fontWeight = FontWeight.SemiBold,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (!undone) {
                    TextButton(
                        onClick = {
                            onUndo()
                            onDismiss()
                        },
                        enabled = canUndo,
                    ) {
                        Text("Rückgängig", fontSize = TextSize.sm, maxLines = 1)
                    }
                } else {
                    Spacer(Modifier.width(72.dp))
                }
            }
            HorizontalDivider(color = c.edgeSoft)

            Column(
                Modifier
                    .fillMaxWidth()
                    .weight(1f, fill = false)
                    .verticalScroll(rememberScrollState())
                    .padding(Space.s4),
                verticalArrangement = Arrangement.spacedBy(Space.s4),
            ) {
                SummaryHeader(title = title, changes = changes, undone = undone)

                changes.pages.forEach { page ->
                    PageDiffCard(
                        page = page,
                        diff = diffs?.get(page.id),
                        loading = page.hasContentChange && diffs == null,
                    )
                }

                if (changes.cards.isNotEmpty()) {
                    ItemSection(title = "Karteikarten", icon = R.drawable.ic_i_cards, items = changes.cards)
                }
                if (changes.decks.isNotEmpty()) {
                    ItemSection(title = "Stapel", icon = R.drawable.ic_i_layers, items = changes.decks)
                }
                if (changes.heftDocs.isNotEmpty()) {
                    ItemSection(title = "Hefte", icon = R.drawable.ic_i_pen_tool, items = changes.heftDocs)
                }
                if (changes.folders.isNotEmpty()) {
                    ItemSection(title = "Heft-Ordner", icon = R.drawable.ic_i_folder, items = changes.folders)
                }
                if (changes.deckConfChanged) {
                    ItemSection(
                        title = "Einstellungen",
                        icon = R.drawable.ic_i_layers,
                        items = listOf(
                            ChatChangeSet.ItemChange(
                                id = "deckConf",
                                label = "Lernoptionen",
                                detail = "Stapel-Einstellungen geändert",
                                kind = ChatChangeSet.ChangeKind.UPDATED,
                                badgeLabel = "Geändert",
                            ),
                        ),
                    )
                }
            }
        }
    }
}

@Composable
private fun SummaryHeader(title: String, changes: ChatChangeSet, undone: Boolean) {
    val c = Impala.colors
    val counts = changes.counts
    Column(verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        Text(title, color = c.text, fontSize = TextSize.md, fontWeight = FontWeight.SemiBold)
        FlowRow(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(Space.s2),
            verticalArrangement = Arrangement.spacedBy(Space.s1),
        ) {
            if (counts.created > 0) CountPill(text = "Neu: ${counts.created}", color = c.success)
            if (counts.updated > 0) CountPill(text = "Geändert: ${counts.updated}", color = c.accent)
            if (counts.deleted > 0) CountPill(text = "Gelöscht: ${counts.deleted}", color = c.danger)
            if (undone) CountPill(text = "Rückgängig gemacht", color = c.text2)
        }
        if (changes.hasContentDiff) {
            Row(horizontalArrangement = Arrangement.spacedBy(Space.s3)) {
                Text("+ hinzugefügt", color = c.success, fontSize = TextSize.xs, fontWeight = FontWeight.Medium)
                Text("− entfernt", color = c.danger, fontSize = TextSize.xs, fontWeight = FontWeight.Medium)
            }
        }
    }
}

@Composable
private fun CountPill(text: String, color: Color) {
    Text(
        text = text,
        color = color,
        fontSize = TextSize.xs,
        fontWeight = FontWeight.Medium,
        maxLines = 1,
        modifier = Modifier
            .clip(CircleShape)
            .background(color.copy(alpha = 0.12f))
            .padding(horizontal = Space.s2, vertical = 3.dp),
    )
}

@Composable
private fun PageDiffCard(page: ChatChangeSet.PageChange, diff: DiffResult?, loading: Boolean) {
    val c = Impala.colors
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(Radius.md))
            .border(1.dp, c.edgeSoft, RoundedCornerShape(Radius.md)),
    ) {
        Column(
            Modifier.fillMaxWidth().background(c.surface).padding(Space.s3),
            verticalArrangement = Arrangement.spacedBy(Space.s1),
        ) {
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.s2),
            ) {
                Icon(painterResource(R.drawable.ic_i_file), null, Modifier.size(14.dp), tint = c.text2)
                Text(
                    page.title,
                    Modifier.weight(1f),
                    color = c.text,
                    fontSize = TextSize.sm,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                CountPill(text = page.badgeLabel, color = page.kind.color())
            }
            if (page.notes.isNotEmpty()) {
                Text(page.notes.joinToString(" · "), color = c.text2, fontSize = TextSize.xs)
            }
        }

        if (page.hasContentChange) {
            HorizontalDivider(color = c.edgeSoft)
            if (loading) {
                Row(
                    Modifier.padding(Space.s3),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Space.s2),
                ) {
                    CircularProgressIndicator(Modifier.size(14.dp), strokeWidth = 2.dp)
                    Text("Unterschiede werden berechnet…", color = c.text2, fontSize = TextSize.xs)
                }
            } else if (diff != null) {
                when (diff) {
                    is DiffResult.Lines -> SelectionContainer {
                        Column(Modifier.fillMaxWidth().padding(vertical = Space.s1)) {
                            diff.lines.forEach { line -> DiffLineRow(line) }
                        }
                    }
                    DiffResult.TooLarge -> LargeDiffFallback(before = page.beforeContent, after = page.afterContent)
                }
            }
        }
    }
}

@Composable
private fun DiffLineRow(line: UnifiedDiffLine) {
    val c = Impala.colors
    when (line) {
        is UnifiedDiffLine.Added -> DiffLineBody("+", line.text, c.success, c.success.copy(alpha = 0.14f))
        is UnifiedDiffLine.Removed -> DiffLineBody("−", line.text, c.danger, c.danger.copy(alpha = 0.14f))
        is UnifiedDiffLine.Same -> DiffLineBody(" ", line.text, c.text2, Color.Transparent)
        is UnifiedDiffLine.Gap -> Text(
            text = if (line.count == 1UL) "··· 1 unveränderte Zeile ···" else "··· ${line.count} unveränderte Zeilen ···",
            color = c.text2,
            fontSize = TextSize.xs,
            textAlign = TextAlign.Center,
            modifier = Modifier
                .fillMaxWidth()
                .background(c.surfaceSubtle)
                .padding(vertical = 6.dp),
        )
    }
}

@Composable
private fun DiffLineBody(mark: String, text: String, markColor: Color, background: Color) {
    val c = Impala.colors
    Row(
        Modifier
            .fillMaxWidth()
            .background(background)
            .padding(horizontal = Space.s2, vertical = 1.5.dp),
        verticalAlignment = Alignment.Top,
    ) {
        BasicText(
            text = mark,
            modifier = Modifier.width(18.dp),
            style = DIFF_MONO.copy(color = markColor, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center),
        )
        BasicText(
            text = text.ifEmpty { " " },
            modifier = Modifier.weight(1f),
            style = DIFF_MONO.copy(color = c.text),
        )
    }
}

@Composable
private fun LargeDiffFallback(before: String, after: String) {
    val c = Impala.colors
    Column(Modifier.fillMaxWidth().padding(Space.s3), verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        Text("Sehr große Änderung: Beide Fassungen stehen untereinander.", color = c.text2, fontSize = TextSize.xs)
        FallbackPane(label = "Vorher", text = before, tint = c.danger)
        FallbackPane(label = "Nachher", text = after, tint = c.success)
    }
}

@Composable
private fun FallbackPane(label: String, text: String, tint: Color) {
    val c = Impala.colors
    Column(verticalArrangement = Arrangement.spacedBy(Space.s1)) {
        Text(label, color = tint, fontSize = TextSize.xs, fontWeight = FontWeight.SemiBold)
        SelectionContainer {
            BasicText(
                text = text.ifEmpty { "—" },
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(Radius.xs))
                    .background(tint.copy(alpha = 0.08f))
                    .padding(Space.s2),
                style = DIFF_MONO.copy(color = c.text),
            )
        }
    }
}

@Composable
private fun ItemSection(title: String, icon: Int, items: List<ChatChangeSet.ItemChange>) {
    val c = Impala.colors
    Column(verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.s1),
        ) {
            Icon(painterResource(icon), null, Modifier.size(13.dp), tint = c.text2)
            Text("$title (${items.size})", color = c.text2, fontSize = TextSize.xs, fontWeight = FontWeight.SemiBold)
        }
        Column(
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(Radius.md))
                .background(c.surface)
                .border(1.dp, c.edgeSoft, RoundedCornerShape(Radius.md)),
        ) {
            items.forEachIndexed { idx, item ->
                if (idx > 0) HorizontalDivider(color = c.edgeSoft)
                Row(
                    Modifier
                        .fillMaxWidth()
                        .padding(horizontal = Space.s3, vertical = Space.s2),
                    verticalAlignment = Alignment.Top,
                    horizontalArrangement = Arrangement.spacedBy(Space.s2),
                ) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(
                            item.label,
                            color = c.text,
                            fontSize = TextSize.sm,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (item.detail != null) {
                            Text(item.detail, color = c.text2, fontSize = TextSize.xs)
                        }
                    }
                    CountPill(text = item.badgeLabel, color = item.kind.color())
                }
            }
        }
    }
}
