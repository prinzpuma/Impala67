package org.impala67.app.editor

import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import kotlinx.coroutines.delay
import org.impala67.app.R
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.ImpalaColors
import org.impala67.app.ui.theme.Literata
import org.impala67.app.ui.theme.Radius
import uniffi.impala_ffi.MdBlock
import uniffi.impala_ffi.MdBlockKind
import uniffi.impala_ffi.MdHeadingLevel
import uniffi.impala_ffi.MdListStyle

/** Eine Reihe Blöcke untereinander (Anzeige; im Editor liefert eine `LazyColumn` die Zeilen selbst). */
@Composable
internal fun BlockList(blocks: List<MdBlock>, ctx: ReadContext, modifier: Modifier = Modifier) {
    val numbers = remember(blocks) { listNumbers(blocks) }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        blocks.forEachIndexed { i, b -> ReadBlock(b, ctx, numbers[b.id], i == 0) }
    }
}

/** Fließtext der Notizen (`.blk-text`), Bezugsgröße für [ReadContext.scale]. */
internal const val NOTE_TEXT_SP = 17f

/** Schriftart je Blocktyp (editor.css: `.blk-text`, `.blk-h1…3`, `.blk-code`), bei Karten auf [base] bezogen. */
internal fun textStyleFor(block: MdBlock, c: ImpalaColors, base: TextStyle? = null): TextStyle {
    val style = noteStyleFor(block, c)
    if (base == null) return style
    if (style.fontSize.value == NOTE_TEXT_SP) return base.merge(TextStyle(color = style.color, textDecoration = style.textDecoration))
    val scale = base.fontSize.value / NOTE_TEXT_SP
    return style.copy(fontSize = style.fontSize * scale, lineHeight = style.lineHeight * scale)
}

private fun noteStyleFor(block: MdBlock, c: ImpalaColors): TextStyle {
    val k = block.kind
    val color = block.textColor?.let { inlineColor(it, c.isDark) } ?: c.text
    val base = TextStyle(color = color, fontFamily = Literata, fontSize = NOTE_TEXT_SP.sp, lineHeight = 27.sp)
    return when {
        k is MdBlockKind.Heading -> when (k.level) {
            MdHeadingLevel.H1 -> base.copy(fontSize = 30.sp, lineHeight = 39.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.7).sp)
            MdHeadingLevel.H2 -> base.copy(fontSize = 24.sp, lineHeight = 31.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.4).sp)
            MdHeadingLevel.H3 -> base.copy(fontSize = 20.sp, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold)
        }
        k is MdBlockKind.Code -> base.copy(fontFamily = FontFamily.Monospace, fontSize = 13.6.sp, lineHeight = 22.sp)
        k is MdBlockKind.ListItem && (k.style as? MdListStyle.Todo)?.checked == true ->
            base.copy(color = c.text2, textDecoration = TextDecoration.LineThrough)
        else -> base
    }
}

/** Platzhalter eines leeren Textblocks (editor.js `ph:`). */
internal fun placeholderFor(block: MdBlock): String = when (val k = block.kind) {
    is MdBlockKind.Heading -> "Überschrift " + (k.level.ordinal + 1)
    is MdBlockKind.ListItem -> if (k.style is MdListStyle.Todo) "To-do" else "Liste"
    is MdBlockKind.Quote -> "Zitat"
    else -> ""
}

/** Ein Block, wie ihn die PWA zeigt. Textblöcke wechseln über [ReadContext.editSlot] ins Eingabefeld. */
@Composable
internal fun ReadBlock(block: MdBlock, ctx: ReadContext, number: Int?, first: Boolean) {
    val c = Impala.colors
    val editing = ctx.editingId == block.id && ctx.editSlot != null
    val selected = ctx.selectedId == block.id && !editing
    var mod: Modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.xs))
    block.bgColor?.let { mod = mod.background(inlineColor(it, c.isDark).copy(alpha = 0.28f)) }
    if (selected) mod = mod.border(2.dp, c.accentBorderColor(), RoundedCornerShape(Radius.xs))
    val tap = ctx.onTap
    if (tap != null && !editing) mod = mod.clickable { tap(block) }
    Box(mod) {
        when (val k = block.kind) {
            is MdBlockKind.Paragraph -> TextBlock(block, ctx, editing, Modifier.padding(vertical = 3.dp, horizontal = 2.dp))
            is MdBlockKind.Heading -> {
                val top = if (first) 0.dp else when (k.level) { MdHeadingLevel.H1 -> 22.dp; MdHeadingLevel.H2 -> 16.dp; MdHeadingLevel.H3 -> 10.dp }
                TextBlock(block, ctx, editing, Modifier.padding(top = top, bottom = 2.dp, start = 2.dp, end = 2.dp))
            }
            is MdBlockKind.ListItem -> ListRow(block, k, ctx, editing, number)
            is MdBlockKind.Quote -> {
                // `.blk-quote`: Akzent-Balken links, leicht getönte Fläche, rechts runde Ecken.
                val bar = c.accent
                TextBlock(
                    block, ctx, editing,
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(topEnd = Radius.sm, bottomEnd = Radius.sm))
                        .background(c.text.copy(alpha = 0.06f)).drawBehind { drawRect(bar, size = Size(3.dp.toPx(), size.height)) }
                        .padding(start = 17.dp, top = 6.dp, end = 14.dp, bottom = 6.dp),
                )
            }
            is MdBlockKind.Code -> CodeBlock(block, k, ctx, editing)
            is MdBlockKind.Divider -> HorizontalDivider(Modifier.padding(vertical = 13.dp), color = c.edge)
            else -> ComplexBlock(block, ctx)
        }
    }
}

@Composable
private fun TextBlock(block: MdBlock, ctx: ReadContext, editing: Boolean, modifier: Modifier) {
    val c = Impala.colors
    val style = textStyleFor(block, c, ctx.base)
    if (editing) {
        ctx.editSlot?.invoke(block, style, modifier)
    } else {
        val styler = remember(c, ctx.onLink) { InlineStyler(c, keepMarkers = false, linkColor = ctx.linkColor(c), onLink = ctx.onLink) }
        val text = block.text()
        if (text.isEmpty()) {
            Text(placeholderFor(block).ifEmpty { " " }, modifier, style = style.copy(color = c.text2.copy(alpha = 0.45f)))
        } else {
            val styled = remember(styler, text) { styler.build(text) }
            MathText(styled, modifier, style = style)
        }
    }
}

@Composable
private fun ListRow(block: MdBlock, k: MdBlockKind.ListItem, ctx: ReadContext, editing: Boolean, number: Int?) {
    val c = Impala.colors
    val lineBox = 28.dp * ctx.scale
    Row(Modifier.padding(start = (k.indent.toInt() * 24).dp), verticalAlignment = Alignment.Top) {
        val style = k.style
        when (style) {
            is MdListStyle.Todo -> {
                val toggle = ctx.onToggleTodo
                Box(
                    Modifier.size(28.dp, lineBox).clip(RoundedCornerShape(Radius.xs)).then(if (toggle != null) Modifier.clickable { toggle(block.id) } else Modifier),
                    contentAlignment = Alignment.Center,
                ) { Checkbox(checked = style.checked, onCheckedChange = null) }
            }
            MdListStyle.Bullet -> Box(Modifier.width(24.dp).heightIn(min = lineBox), contentAlignment = Alignment.Center) {
                Text("•", color = c.text, fontSize = 16.sp * ctx.scale)
            }
            MdListStyle.Number -> Box(Modifier.width(28.dp * ctx.scale).padding(top = 3.dp, end = 2.dp), contentAlignment = Alignment.TopEnd) {
                Text("${number ?: 1}.", style = textStyleFor(block, c, ctx.base).copy(textAlign = TextAlign.End, fontFeatureSettings = "tnum"), softWrap = false)
            }
        }
        Box(Modifier.weight(1f)) { TextBlock(block, ctx, editing, Modifier.padding(vertical = 3.dp, horizontal = 2.dp)) }
    }
}

@Composable
private fun CodeBlock(block: MdBlock, k: MdBlockKind.Code, ctx: ReadContext, editing: Boolean) {
    val c = Impala.colors
    val diagram = diagramKind(k.language)
    // Diagramme zeigen die Grafik; beim Bearbeiten Code mit Live-Vorschau darunter (350 ms wie die PWA).
    if (diagram != null && !editing) {
        RichBlock(diagram, k.text, Modifier.padding(vertical = 4.dp))
        return
    }
    val shape = RoundedCornerShape(Radius.sm)
    Column(
        Modifier.fillMaxWidth().padding(vertical = 4.dp).clip(shape).background(c.surfaceSubtle).border(1.dp, c.edgeSoft, shape)
            .padding(horizontal = 16.dp, vertical = 10.dp),
    ) {
        if (!editing) {
            // Kopier-Knopf am Codeblock (app.js:374–385): Haken für einen Moment, Toast „Code kopiert.“
            val clipboard = LocalClipboardManager.current
            val context = LocalContext.current
            var copied by remember { mutableStateOf(false) }
            LaunchedEffect(copied) { if (copied) { delay(1500); copied = false } }
            Row(Modifier.fillMaxWidth().padding(bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(k.language, Modifier.weight(1f), color = c.text2, fontSize = 12.sp)
                Icon(
                    painterResource(if (copied) R.drawable.ic_i_check else R.drawable.ic_i_copy),
                    "Code kopieren",
                    Modifier.size(22.dp).clip(RoundedCornerShape(Radius.xs)).clickable {
                        clipboard.setText(AnnotatedString(k.text))
                        copied = true
                        Toast.makeText(context, "Code kopiert.", Toast.LENGTH_SHORT).show()
                    }.padding(4.dp),
                    tint = c.text2,
                )
            }
        } else if (k.language.isNotEmpty()) Text(k.language, color = c.text2, fontSize = 12.sp, modifier = Modifier.padding(bottom = 4.dp))
        if (editing) {
            ctx.editSlot?.invoke(block, textStyleFor(block, c), Modifier.fillMaxWidth())
            if (diagram != null) RichBlock(diagram, k.text, Modifier.padding(top = 8.dp), debounceMs = 350)
        } else {
            val text = k.text.ifEmpty { " " }
            Text(text, Modifier.horizontalScroll(rememberScrollState()), style = textStyleFor(block, c, ctx.base), softWrap = false)
        }
    }
}

private fun ImpalaColors.accentBorderColor() = accent.copy(alpha = if (isDark) 0.6f else 0.7f)
