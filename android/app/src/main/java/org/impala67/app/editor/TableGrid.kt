package org.impala67.app.editor

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.ImpalaColors
import org.impala67.app.ui.theme.Literata
import org.impala67.app.ui.theme.Radius

/**
 * Raster einer Tabelle wie `.blk-table` (editor.css): runder Rahmen und Kopfzeile in Akzent-Tönung, feine
 * Linien zwischen den Zellen, volle Breite. Kein Wort bricht mittendrin um: Passen die Spalten dafür nicht
 * nebeneinander, lässt sich die Tabelle waagerecht schieben. [rows] sind die Rohtexte der Zellen.
 */
@Composable
internal fun TableGrid(rows: List<List<String>>, cols: Int, cell: @Composable (row: Int, col: Int) -> Unit) {
    val c = Impala.colors
    val compact = Impala.appearance.compact
    val padH = if (compact) 10.dp else 14.dp
    var widthPx by remember { mutableIntStateOf(0) }
    val density = LocalDensity.current
    val measurer = rememberTextMeasurer()
    val header = tableCellStyle(c, header = true)
    val widths = remember(rows, cols, widthPx, density, header, padH) {
        val need = List(cols) { col ->
            // Formeln zählen nicht mit: Ihr Rohtext ist viel länger als das gesetzte Bild.
            val words = rows.flatMap { it.getOrElse(col) { "" }.replace(MATH, "").split(SPACE) }
            val word = words.maxByOrNull { it.length }.orEmpty().take(MAX_WORD)
            with(density) { measurer.measure(word, header, maxLines = 1).size.width.toDp() } + padH * 2 + 2.dp
        }
        columnWidths(need, with(density) { widthPx.toDp() })
    }
    val shape = RoundedCornerShape(Radius.md)
    Box(Modifier.fillMaxWidth().padding(vertical = 6.dp).onSizeChanged { widthPx = it.width }.horizontalScroll(rememberScrollState())) {
        Column(Modifier.clip(shape).border(1.dp, c.accent.copy(alpha = 0.3f), shape)) {
            for (r in rows.indices) {
                Row(
                    Modifier.height(IntrinsicSize.Min)
                        .then(if (r == 0) Modifier.background(c.accent.copy(alpha = 0.13f)) else Modifier)
                        .drawBehind { if (r < rows.lastIndex) drawLine(c.edgeSoft, Offset(0f, size.height), Offset(size.width, size.height), 1.dp.toPx()) },
                ) {
                    for (col in 0 until cols) {
                        Box(
                            Modifier.width(widths[col]).fillMaxHeight()
                                .drawBehind { if (col > 0) drawLine(c.edgeSoft, Offset.Zero, Offset(0f, size.height), 1.dp.toPx()) }
                                .padding(horizontal = padH, vertical = if (compact) 7.dp else 10.dp),
                        ) { cell(r, col) }
                    }
                }
            }
        }
    }
}

private val MIN_COL = 96.dp

/** Längere „Wörter“ (Links, Code) dürfen umbrechen. */
private const val MAX_WORD = 24
private val MATH = Regex("""\$[^$]*\$""")
private val SPACE = Regex("""\s+|<br\s*/?>""")

/** Gleich breite Spalten, solange jede ihr längstes Wort fasst; sonst bekommt jede, was sie braucht, und den Rest anteilig. */
private fun columnWidths(need: List<Dp>, room: Dp): List<Dp> {
    val min = need.map { maxOf(MIN_COL, it) }
    val even = room / need.size.coerceAtLeast(1)
    if (min.all { it <= even }) return min.map { even }
    val rest = (room - min.fold(0.dp) { a, b -> a + b }).coerceAtLeast(0.dp) / need.size
    return min.map { it + rest }
}

/** Zellentext (`.blk-cell`), Kopfzeile halbfett. */
internal fun tableCellStyle(c: ImpalaColors, header: Boolean) =
    TextStyle(color = c.text, fontFamily = Literata, fontSize = 14.sp, lineHeight = 21.sp, fontWeight = if (header) FontWeight.SemiBold else null)
