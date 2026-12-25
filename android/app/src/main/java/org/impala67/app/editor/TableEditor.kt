package org.impala67.app.editor

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.study.LearningInput
import org.impala67.app.ui.theme.Impala
import uniffi.impala_ffi.MdInlineKind
import uniffi.impala_ffi.mdInlineRuns

private val CELL_BR = Regex("<br\\s*/?>", RegexOption.IGNORE_CASE)

/**
 * Tabelle mit direkt bearbeitbaren Zellen (web/editor-table.js): Tab/Shift+Tab zur Nachbarzelle,
 * Tab in der letzten Zelle legt eine Zeile an, Enter springt in die Zelle darunter, ↑/↓ wechseln
 * die Zeile, Rücktaste in leerer Zelle geht zurück. Darunter „+ Zeile“ und „+ Spalte“.
 */
@Composable
internal fun TableEditor(id: String, rows: List<List<String>>, onChange: (List<List<String>>) -> Unit) {
    val c = Impala.colors
    val cols = rows.maxOfOrNull { it.size } ?: 0
    val grid = remember(rows) { rows.map { r -> List(cols) { r.getOrElse(it) { "" } } } }
    val focus = remember(id) { mutableMapOf<Pair<Int, Int>, FocusRequester>() }
    var pending by remember(id) { mutableStateOf<Pair<Int, Int>?>(null) }
    var focused by remember(id) { mutableStateOf<Pair<Int, Int>?>(null) }
    LaunchedEffect(pending, grid) {
        pending?.let { p -> focus[p]?.let { runCatching { it.requestFocus() } }; pending = null }
    }

    fun set(r: Int, col: Int, text: String) = onChange(grid.mapIndexed { i, row -> if (i == r) row.mapIndexed { j, v -> if (j == col) text else v } else row })
    fun addRow(): Int { onChange(grid + listOf(List(cols) { "" })); return grid.size }
    fun addCol() = onChange(grid.map { it + "" })
    fun go(r: Int, col: Int) {
        when {
            col >= cols && r + 1 < grid.size -> pending = (r + 1) to 0
            col >= cols -> pending = addRow() to 0
            col < 0 && r > 0 -> pending = (r - 1) to (cols - 1)
            col < 0 -> Unit
            r >= grid.size -> pending = addRow() to col
            r >= 0 -> pending = r to col
        }
    }

    Column(Modifier.padding(vertical = 4.dp)) {
        TableGrid(grid.size, cols) { r, col ->
            val here = r to col
            val cell = grid[r][col]
            // Formeln, Links und Formate stehen gesetzt da; zum Feld mit Rohtext wird die Zelle beim Antippen.
            val rich = remember(cell) { mdInlineRuns(cell).any { it.kind != MdInlineKind.TEXT } }
            if (rich && focused != here && pending != here) {
                val styled = remember(cell, c) { InlineStyler(c, keepMarkers = false).build(cell.replace(CELL_BR, "\n")) }
                Box(Modifier.fillMaxSize().clickable { pending = here }) { MathText(styled, style = tableCellStyle(c, r == 0)) }
            } else {
                CellField(
                    cell, r == 0,
                    Modifier.focusRequester(focus.getOrPut(here) { FocusRequester() })
                        .onFocusChanged { if (it.isFocused) focused = here else if (focused == here) focused = null }
                        .onPreviewKeyEvent { e ->
                            if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                            when (e.key) {
                                Key.Tab -> { go(r, if (e.isShiftPressed) col - 1 else col + 1); true }
                                Key.Enter, Key.NumPadEnter -> { go(r + 1, col); true }
                                // Shift+↑/↓ markiert in der Zelle.
                                Key.DirectionUp -> if (r > 0 && !e.isShiftPressed) { go(r - 1, col); true } else false
                                Key.DirectionDown -> if (r + 1 < grid.size && !e.isShiftPressed) { go(r + 1, col); true } else false
                                Key.Backspace -> if (cell.isEmpty() && (col > 0 || r > 0)) { go(r, col - 1); true } else false
                                else -> false
                            }
                        },
                    onText = { set(r, col, it) },
                    onEnter = { go(r + 1, col) },
                )
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            TextButton(onClick = { pending = addRow() to 0 }) { Text("+ Zeile", color = c.text2, fontSize = 13.sp) }
            TextButton(onClick = { addCol(); pending = 0 to cols }) { Text("+ Spalte", color = c.text2, fontSize = 13.sp) }
        }
    }
}

/** Eingabefeld einer Zelle; `<br>` steht darin als Zeilenumbruch. */
@Composable
private fun CellField(cell: String, header: Boolean, modifier: Modifier, onText: (String) -> Unit, onEnter: () -> Unit) {
    val c = Impala.colors
    val shown = cell.replace(CELL_BR, "\n")
    BasicTextField(
        value = shown,
        onValueChange = { v ->
            LearningInput.typed()
            // Enter der Bildschirmtastatur kommt als EIN neuer Zeilenumbruch: wie Enter →
            // Zelle darunter. Eingefügter Text mit Umbrüchen bleibt dagegen erhalten.
            if (isTypedNewline(shown, v)) onEnter() else onText(v.replace("\n", "<br>"))
        },
        modifier = modifier.fillMaxWidth(),
        textStyle = tableCellStyle(c, header),
        cursorBrush = SolidColor(c.accent),
        visualTransformation = remember(c) { InlineTransformation(InlineStyler(c, keepMarkers = true)) },
    )
}

/** Unterscheidet sich [after] von [before] nur durch ein eingefügtes `\n` (Enter statt Einfügen)? */
private fun isTypedNewline(before: String, after: String): Boolean {
    if (after.length != before.length + 1) return false
    val k = before.indices.firstOrNull { before[it] != after[it] } ?: before.length
    return after[k] == '\n' && after.removeRange(k, k + 1) == before
}
