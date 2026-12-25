package org.impala67.app.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.dp
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space

/** Gefüllte Karte ohne Rand (`.settings-group-card`), zwischen den Zeilen eine eingerückte Haarlinie. */
@Composable
internal fun SettingsCard(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val c = Impala.colors
    var lines by remember { mutableStateOf(emptyList<Int>()) }
    Layout(
        content,
        modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.xl)).background(c.surface).drawBehind {
            val inset = Space.s4.toPx()
            for (y in lines) drawLine(c.edgeSoft, Offset(inset, y.toFloat()), Offset(size.width - inset, y.toFloat()), 1.dp.toPx())
        },
    ) { rows, constraints ->
        val placed = rows.map { it.measure(constraints.copy(minWidth = 0, minHeight = 0)) }
        val tops = placed.runningFold(0) { y, row -> y + row.height }
        lines = placed.indices.filter { tops[it] > 0 && placed[it].height > 0 }.map { tops[it] }
        layout(constraints.maxWidth, tops.last()) { placed.forEachIndexed { i, row -> row.place(0, tops[i]) } }
    }
}
