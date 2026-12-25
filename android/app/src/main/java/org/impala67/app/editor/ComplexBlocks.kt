package org.impala67.app.editor

import org.impala67.app.core.upright
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.widget.Toast
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.ui.components.PanelCard
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Literata
import org.impala67.app.ui.theme.Radius
import uniffi.impala_ffi.MdBlock
import uniffi.impala_ffi.MdBlockKind

private val BR = Regex("<br\\s*/?>", RegexOption.IGNORE_CASE)

/** Blöcke ohne direkt tippbaren Text: Bild, Heft, Datei, Formel, Tabelle, Callout, Toggle, Spalten, Unbekanntes. */
@Composable
internal fun ComplexBlock(block: MdBlock, ctx: ReadContext) {
    val c = Impala.colors
    val editable = ctx.onEditRaw != null && block.kind.let {
        it is MdBlockKind.Table || it is MdBlockKind.Callout || it is MdBlockKind.Toggle ||
            it is MdBlockKind.Columns || it is MdBlockKind.Other || it is MdBlockKind.Math
    }
    Box(Modifier.fillMaxWidth()) {
        // Der Callout hat rechts eigenen Innenabstand für den Stift und bleibt so breit wie der Text darüber.
        val pen = if (editable) 36.dp else 0.dp
        Box(Modifier.fillMaxWidth().padding(end = if (block.kind is MdBlockKind.Callout) 0.dp else pen)) {
            when (val k = block.kind) {
                is MdBlockKind.Image -> ImageBlock(k, ctx.store)
                is MdBlockKind.Heft -> LinkCard(R.drawable.ic_i_notebook, "Heft") { ctx.onOpenPage?.invoke(k.heftId) }
                is MdBlockKind.File -> FileBlock(k, ctx.store)
                is MdBlockKind.Math -> RichBlock(RichKind.Math, k.text, Modifier.padding(horizontal = 8.dp, vertical = 4.dp), fontPx = MATH_PX * ctx.scale)
                is MdBlockKind.Table -> ctx.onTableEdit?.let { edit -> TableEditor(block.id, k.rows) { edit(block.id, it) } } ?: TableBlock(k.rows, ctx)
                is MdBlockKind.Callout -> CalloutBlock(k, ctx, pen)
                is MdBlockKind.Toggle -> ToggleBlock(block.id, k, ctx)
                is MdBlockKind.Columns -> Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                    k.columns.forEach { col -> BlockList(col, ctx.forChildren(), Modifier.weight(1f)) }
                }
                is MdBlockKind.Other -> Text(k.text, Modifier.padding(3.dp), color = c.text, fontSize = 16.sp * ctx.scale, lineHeight = 25.sp * ctx.scale)
                else -> Unit
            }
        }
        if (editable) {
            IconButton(onClick = { ctx.onEditRaw?.invoke(block) }, Modifier.align(Alignment.TopEnd).size(36.dp)) {
                Icon(painterResource(R.drawable.ic_i_pen), "Als Markdown bearbeiten", Modifier.size(18.dp), tint = c.text2)
            }
        }
    }
}

@Composable
private fun LinkCard(icon: Int, label: String, onClick: () -> Unit) {
    val c = Impala.colors
    PanelCard(Modifier.fillMaxWidth(), color = c.surface, onClick = onClick) {
        Row(Modifier.padding(horizontal = 14.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Icon(painterResource(icon), null, Modifier.size(20.dp), tint = c.text2)
            Text(label, color = c.text, fontSize = 15.sp)
        }
    }
}

/** Datei/Medium: Antippen öffnet die Datei mit einer App des Geräts. */
@Composable
private fun FileBlock(k: MdBlockKind.File, store: ImpalaStore?) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    LinkCard(R.drawable.ic_i_paperclip, k.name.ifEmpty { "Datei" }) {
        if (store != null) scope.launch {
            openBlob(context, store, k.src, k.name)?.let { Toast.makeText(context, it, Toast.LENGTH_SHORT).show() }
        }
    }
}

@Composable
private fun ImageBlock(k: MdBlockKind.Image, store: ImpalaStore?) {
    val c = Impala.colors
    // Bilder liegen als Blob im Kern (`img:…`, auch `file:…`).
    val id = blobId(k.src)
    val bitmap by produceState<Bitmap?>(null, id, store) {
        value = null
        if (id != null && store != null) value = store.awaitFile(id) { decodeSampled(it, 1600) }
    }
    val shape = RoundedCornerShape(Radius.md)
    val bmp = bitmap
    if (bmp != null) {
        val maxW = with(LocalDensity.current) { bmp.width.toDp() }
        Image(
            bmp.asImageBitmap(), k.alt.ifEmpty { null }, Modifier.widthIn(max = maxW).fillMaxWidth().padding(vertical = 6.dp).clip(shape),
            contentScale = ContentScale.FillWidth,
        )
    } else {
        Box(Modifier.fillMaxWidth().height(96.dp).clip(shape).background(c.surface), contentAlignment = Alignment.Center) {
            Text(k.alt.ifEmpty { "Bild" }, color = c.text2, fontSize = 13.sp)
        }
    }
}

private fun decodeSampled(bytes: ByteArray, maxSide: Int): Bitmap? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    var sample = 1
    while (maxOf(bounds.outWidth, bounds.outHeight) / sample > maxSide) sample *= 2
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })?.upright { bytes.inputStream() }
}

@Composable
private fun TableBlock(rows: List<List<String>>, ctx: ReadContext) {
    val c = Impala.colors
    val styler = remember(c, ctx.onLink) { InlineStyler(c, keepMarkers = false, linkColor = ctx.linkColor(c), onLink = ctx.onLink) }
    TableGrid(rows.size, rows.maxOfOrNull { it.size } ?: 0) { r, col ->
        val cell = rows[r].getOrElse(col) { "" }
        MathText(remember(styler, cell) { styler.build(cell.replace(BR, "\n")) }, style = tableCellStyle(c, r == 0))
    }
}

@Composable
private fun CalloutBlock(k: MdBlockKind.Callout, ctx: ReadContext, pen: Dp) {
    val c = Impala.colors
    val tone = inlineColor(k.color, c.isDark)
    val shape = RoundedCornerShape(Radius.lg)
    Row(
        Modifier.fillMaxWidth().padding(vertical = 4.dp).clip(shape).background(tone.copy(alpha = 0.14f)).border(1.dp, c.surfaceHover, shape)
            .padding(start = 14.dp, top = 16.dp, end = maxOf(16.dp, pen), bottom = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.padding(top = 6.dp).size(18.dp).clip(CircleShape).background(tone))
        BlockList(k.children, ctx.forChildren(), Modifier.weight(1f))
    }
}

@Composable
private fun ToggleBlock(id: String, k: MdBlockKind.Toggle, ctx: ReadContext) {
    val c = Impala.colors
    // Im Editor steht der Zustand in der Seite (`<details open>`), in der reinen Anzeige nur lokal.
    var localOpen by rememberSaveable(id) { mutableStateOf(k.open) }
    val persist = ctx.onToggleOpen
    val open = if (persist != null) k.open else localOpen
    val styler = remember(c, ctx.onLink) { InlineStyler(c, keepMarkers = false, linkColor = ctx.linkColor(c), onLink = ctx.onLink) }
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.xs))
                .clickable { if (persist != null) persist(id) else localOpen = !localOpen }.padding(vertical = 3.dp),
            verticalAlignment = Alignment.Top,
        ) {
            Box(Modifier.size(24.dp, 27.dp * ctx.scale), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.ic_i_chevron_right), if (open) "Zuklappen" else "Aufklappen", Modifier.size(16.dp).rotate(if (open) 90f else 0f), tint = c.text2)
            }
            val styled = remember(styler, k.summary) { styler.build(k.summary) }
            MathText(styled, Modifier.weight(1f), style = TextStyle(color = c.text, fontFamily = Literata, fontSize = NOTE_TEXT_SP.sp * ctx.scale, lineHeight = 27.sp * ctx.scale))
        }
        AnimatedVisibility(open) {
            BlockList(k.children, ctx.forChildren(), Modifier.padding(start = 24.dp))
        }
    }
}
