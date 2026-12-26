package org.impala67.app.home

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.heft.HeftLastPage
import org.impala67.app.notes.pageIconRes
import org.impala67.app.notes.pageIconTint
import org.impala67.app.notes.pageTitle
import org.impala67.app.ui.components.EaseOut
import org.impala67.app.ui.theme.FachColors
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.LocalAppearance
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.HomeSheet
import uniffi.impala_ffi.PageKind
import uniffi.impala_ffi.PageSummary

/** Heft-Vorschaubild (kommt aus dem Heft-Modul). */
typealias HeftThumb = @Composable (pageId: String, modifier: Modifier) -> Unit

private val SheetTop = 28.dp
private val SheetLeft = 24.dp
private val SheetShape = RoundedCornerShape(Radius.sm)

/**
 * Blätter-Mappe (`.hv-tray`): die zuletzt bearbeiteten Seiten als Blätter. Zeigen (Maus) oder seitlich
 * darüberwischen hebt ein Blatt an und beschriftet die Mappe; Tippen öffnet die Seite.
 */
// funktion: lernen.startseite-mappe
@Composable
fun HomeTray(sheets: List<HomeSheet>, height: Dp, onOpen: (String) -> Unit, onNewPage: () -> Unit, heftThumbnail: HeftThumb, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val box = modifier.height(height).clip(RoundedCornerShape(Radius.xl)).background(c.text.copy(alpha = 0.06f))
    if (sheets.isEmpty()) {
        EmptyTray(box.clickable(onClick = onNewPage))
        return
    }
    // Kommt eine andere Seite nach vorn, ist sie das angehobene Blatt.
    val newest = sheets.first().page.id
    var upId by remember(newest) { mutableStateOf(newest) }
    val up = sheets.indexOfFirst { it.page.id == upId }.coerceAtLeast(0)

    BoxWithConstraints(box) {
        val sheetH = height - 46.dp
        val sheetW = sheetH * 0.72f
        val step = (maxWidth - SheetLeft * 2 - sheetW) / 6
        val current by rememberUpdatedState(sheets)
        val swipe = Modifier.pointerInput(step, newest) {
            detectHorizontalDragGestures { change, _ ->
                val i = ((change.position.x.toDp() - SheetLeft) / step).toInt().coerceIn(0, current.lastIndex)
                current.getOrNull(i)?.let { upId = it.page.id }
            }
        }
        Box(Modifier.fillMaxSize().then(swipe)) {
            sheets.forEachIndexed { i, sheet ->
                Sheet(
                    sheet, raised = i == up, heftThumbnail,
                    Modifier.offset(x = SheetLeft + step * i, y = SheetTop).size(sheetW, sheetH),
                    onRaise = { upId = sheet.page.id }, onOpen = { onOpen(sheet.page.id) },
                )
            }
        }
        Lip(sheets[up], Modifier.align(Alignment.BottomCenter)) { onOpen(sheets[up].page.id) }
    }
}

@Composable
private fun EmptyTray(modifier: Modifier) {
    Column(modifier.fillMaxWidth(), Arrangement.spacedBy(Space.s2, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        Text("Erste Seite anlegen", fontSize = TextSize.lg, fontWeight = FontWeight.SemiBold, color = Impala.colors.text)
        Text("Hier liegen später deine zuletzt bearbeiteten Seiten.", fontSize = TextSize.sm, color = Impala.colors.text2)
    }
}

/** Ein Blatt: Farbstreifen des Fachs, darunter Heftseite, „PDF“ oder die ersten Textzeilen. */
@Composable
private fun Sheet(sheet: HomeSheet, raised: Boolean, heftThumbnail: HeftThumb, modifier: Modifier, onRaise: () -> Unit, onOpen: () -> Unit) {
    val c = Impala.colors
    val still = LocalAppearance.current.reduceMotion
    val lift by animateDpAsState(if (raised) (-14).dp else 0.dp, if (still) snap() else tween(220, easing = EaseOut), label = "sheet")
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    LaunchedEffect(hovered) { if (hovered) onRaise() }
    val heft = sheet.page.kind == PageKind.HEFT
    val title = pageTitle(sheet.page)
    Box(
        modifier.offset(y = lift).shadow(if (raised) 6.dp else 2.dp, SheetShape).clip(SheetShape).background(if (heft) c.paper else c.panel)
            .border(1.dp, c.edgeSoft, SheetShape).hoverable(interaction).clickable(onClick = onOpen)
            .semantics { contentDescription = title },
    ) {
        when {
            heft -> heftThumbnail(sheet.page.id, Modifier.matchParentSize())
            sheet.page.pdfId != null -> Text(
                "PDF", Modifier.padding(horizontal = Space.s3).padding(top = Space.s5),
                fontSize = TextSize.md, fontWeight = FontWeight.SemiBold, color = c.text2,
            )
            else -> Column(Modifier.padding(horizontal = Space.s3).padding(top = Space.s5)) {
                sheet.excerpt.ifEmpty { listOf("Leere Seite") }.forEach {
                    Text(it, fontSize = TextSize.xs3, lineHeight = TextSize.xs3 * 1.7f, color = c.text2, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        Box(Modifier.fillMaxWidth().height(6.dp).background(fachColor(sheet.color)))
    }
}

/** Vorderkante der Mappe (`.hv-lip`): Titel, Fach, Ort und Zeit des angehobenen Blatts. */
@Composable
private fun Lip(sheet: HomeSheet, modifier: Modifier, onOpen: () -> Unit) {
    val c = Impala.colors
    val shape = RoundedCornerShape(bottomStart = Radius.xl, bottomEnd = Radius.xl)
    Row(
        modifier.fillMaxWidth().height(if (LocalAppearance.current.compact) 62.dp else 78.dp)
            .shadow(12.dp, shape).background(c.panel, shape).border(1.dp, c.edgeSoft, shape)
            .clickable(onClick = onOpen).padding(horizontal = 24.dp),
        horizontalArrangement = Arrangement.spacedBy(Space.s4), verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            PageLabel(sheet.page, 19.sp, FontWeight.SemiBold)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s2)) {
                Swatch(sheet.color)
                Text(sheetMeta(sheet), fontSize = TextSize.xs, color = c.text2, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        Text("Weitermachen", fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold, color = c.accent)
    }
}

/** „Mathematik, Seite 3 von 12, vor 5 Min.“ */
private fun sheetMeta(sheet: HomeSheet): String {
    val page = sheet.page
    val place = when {
        page.kind == PageKind.HEFT -> {
            val n = sheet.heftPages.toInt().coerceAtLeast(1)
            "Seite ${HeftLastPage[page.id].coerceIn(0, n - 1) + 1} von $n"
        }
        page.pdfId != null -> "PDF"
        else -> "Notiz"
    }
    return listOf(sheet.subject, place, HomeText.whenText(page.updated)).filter { it.isNotEmpty() }.joinToString(", ")
}

/** Selbst gewähltes Seitensymbol und Titel (`title()` in home-view.js), einzeilig gekürzt. */
@Composable
internal fun PageLabel(page: PageSummary, size: TextUnit, weight: FontWeight, modifier: Modifier = Modifier) {
    val c = Impala.colors
    Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s1_5)) {
        if (page.icon.isNotBlank()) Icon(painterResource(pageIconRes(page)), null, Modifier.size(16.dp), tint = pageIconTint(page, c))
        Text(pageTitle(page), fontSize = size, fontWeight = weight, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** Farbpunkt eines Fachs (`.hv-swatch`). */
@Composable
internal fun Swatch(color: UByte) = Box(Modifier.size(10.dp).clip(RoundedCornerShape(3.dp)).background(fachColor(color)))

internal fun fachColor(color: UByte) = FachColors[color.toInt().coerceIn(FachColors.indices)]
