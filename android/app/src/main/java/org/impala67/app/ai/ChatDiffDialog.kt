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
import org.impala67.app.notes.iconDrawable
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.AiChangeKind
import uniffi.impala_ffi.AiChangeSection
import uniffi.impala_ffi.AiChanges
import uniffi.impala_ffi.AiDiffLine
import uniffi.impala_ffi.AiDiffMark
import uniffi.impala_ffi.AiPageChange
import uniffi.impala_ffi.aiDiffLines

@Composable
private fun AiChangeKind.color(): Color = when (this) {
    AiChangeKind.CREATED -> Impala.colors.success
    AiChangeKind.UPDATED -> Impala.colors.accent
    AiChangeKind.DELETED -> Impala.colors.danger
}

private val DIFF_MONO = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 12.5.sp, lineHeight = 18.sp)

// funktion: lernen.aenderungskarte
/** Dialog mit Zusammenfassung und Zeilen-Diff einer KI-Änderungskarte (`openChangePreview` / `diffLines`). */
@Composable
internal fun ChatDiffDialog(
    title: String,
    changes: AiChanges,
    undone: Boolean,
    canUndo: Boolean,
    onUndo: () -> Unit,
    onDismiss: () -> Unit,
) {
    val c = Impala.colors
    /** Zeilenvergleich je Seite; fehlt eine berechnete Seite, war die Änderung zu groß. */
    var diffs by remember(changes) { mutableStateOf<Map<AiPageChange, List<AiDiffLine>>?>(null) }

    LaunchedEffect(changes) {
        diffs = withContext(Dispatchers.Default) {
            changes.pages.filter { it.contentChanged }
                .mapNotNull { page -> aiDiffLines(page.before, page.after)?.let { page to it } }
                .toMap()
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
                    PageDiffCard(page, diff = diffs?.get(page), loading = page.contentChanged && diffs == null)
                }
                changes.sections.forEach { ItemSection(it) }
            }
        }
    }
}

@Composable
private fun SummaryHeader(title: String, changes: AiChanges, undone: Boolean) {
    val c = Impala.colors
    Column(verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        Text(title, color = c.text, fontSize = TextSize.md, fontWeight = FontWeight.SemiBold)
        FlowRow(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(Space.s2),
            verticalArrangement = Arrangement.spacedBy(Space.s1),
        ) {
            changes.counts.forEach { CountPill(text = it.text, color = it.kind.color()) }
            if (undone) CountPill(text = "Rückgängig gemacht", color = c.text2)
        }
        if (changes.pages.any { it.contentChanged }) {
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
private fun PageDiffCard(page: AiPageChange, diff: List<AiDiffLine>?, loading: Boolean) {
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
                CountPill(text = page.badge, color = page.kind.color())
            }
            if (page.detail.isNotEmpty()) {
                Text(page.detail, color = c.text2, fontSize = TextSize.xs)
            }
        }

        if (page.contentChanged) {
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
                SelectionContainer {
                    Column(Modifier.fillMaxWidth().padding(vertical = Space.s1)) {
                        diff.forEach { line -> DiffLineRow(line) }
                    }
                }
            } else {
                LargeDiffFallback(before = page.before, after = page.after)
            }
        }
    }
}

@Composable
private fun DiffLineRow(line: AiDiffLine) {
    val c = Impala.colors
    when (line.mark) {
        AiDiffMark.ADDED -> DiffLineBody("+", line.text, c.success, c.success.copy(alpha = 0.14f))
        AiDiffMark.REMOVED -> DiffLineBody("−", line.text, c.danger, c.danger.copy(alpha = 0.14f))
        AiDiffMark.SAME -> DiffLineBody(" ", line.text, c.text2, Color.Transparent)
        AiDiffMark.GAP -> Text(
            text = line.text,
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
private fun ItemSection(section: AiChangeSection) {
    val c = Impala.colors
    Column(verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.s1),
        ) {
            Icon(painterResource(iconDrawable(section.icon)), null, Modifier.size(13.dp), tint = c.text2)
            Text("${section.title} (${section.items.size})", color = c.text2, fontSize = TextSize.xs, fontWeight = FontWeight.SemiBold)
        }
        Column(
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(Radius.md))
                .background(c.surface)
                .border(1.dp, c.edgeSoft, RoundedCornerShape(Radius.md)),
        ) {
            section.items.forEachIndexed { idx, item ->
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
                        if (item.detail.isNotEmpty()) {
                            Text(item.detail, color = c.text2, fontSize = TextSize.xs)
                        }
                    }
                    CountPill(text = item.badge, color = item.kind.color())
                }
            }
        }
    }
}
