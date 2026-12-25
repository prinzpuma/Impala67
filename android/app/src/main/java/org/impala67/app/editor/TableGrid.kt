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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.ImpalaColors
import org.impala67.app.ui.theme.Literata
import org.impala67.app.ui.theme.Radius

/**
 * Raster einer Tabelle wie `.blk-table` (editor.css): runder Rahmen und Kopfzeile in Akzent-Tönung, feine
 * Linien zwischen den Zellen, volle Breite. Gescrollt wird erst, wenn die Mindestbreiten nicht mehr passen.
 */
@Composable
internal fun TableGrid(rowCount: Int, cols: Int, cell: @Composable (row: Int, col: Int) -> Unit) {
    val c = Impala.colors
    val compact = Impala.appearance.compact
    var widthPx by remember { mutableIntStateOf(0) }
    val room = with(LocalDensity.current) { widthPx.toDp() }
    val colWidth = maxOf(MIN_COL, room / cols.coerceAtLeast(1))
    val shape = RoundedCornerShape(Radius.md)
    Box(Modifier.fillMaxWidth().padding(vertical = 6.dp).onSizeChanged { widthPx = it.width }.horizontalScroll(rememberScrollState())) {
        Column(Modifier.clip(shape).border(1.dp, c.accent.copy(alpha = 0.3f), shape)) {
            for (r in 0 until rowCount) {
                Row(
                    Modifier.height(IntrinsicSize.Min)
                        .then(if (r == 0) Modifier.background(c.accent.copy(alpha = 0.13f)) else Modifier)
                        .drawBehind { if (r + 1 < rowCount) drawLine(c.edgeSoft, Offset(0f, size.height), Offset(size.width, size.height), 1.dp.toPx()) },
                ) {
                    for (col in 0 until cols) {
                        Box(
                            Modifier.width(colWidth).fillMaxHeight()
                                .drawBehind { if (col > 0) drawLine(c.edgeSoft, Offset.Zero, Offset(0f, size.height), 1.dp.toPx()) }
                                .padding(horizontal = if (compact) 10.dp else 14.dp, vertical = if (compact) 7.dp else 10.dp),
                        ) { cell(r, col) }
                    }
                }
            }
        }
    }
}

private val MIN_COL = 96.dp

/** Zellentext (`.blk-cell`), Kopfzeile halbfett. */
internal fun tableCellStyle(c: ImpalaColors, header: Boolean) =
    TextStyle(color = c.text, fontFamily = Literata, fontSize = 14.sp, lineHeight = 21.sp, fontWeight = if (header) FontWeight.SemiBold else null)
