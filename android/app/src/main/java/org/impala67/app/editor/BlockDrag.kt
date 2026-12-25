package org.impala67.app.editor

import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.LocalPinnableContainer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.dp
import uniffi.impala_ffi.MdCommand

/** So nah am Rand der Liste scrollt sie beim Ziehen mit. */
private val EDGE = 72.dp

/** Block am Griff verschieben: Ziel ist die Lücke unter dem Finger, gesetzt wird erst beim Loslassen. */
@Stable
internal class BlockDrag(private val vm: EditorViewModel, private val list: LazyListState) {
    /** Ziel einer Bewegung: vor diesem Block, `null` = ans Ende. */
    private data class Gap(val before: String?)

    var dragged by mutableStateOf<String?>(null); private set
    private var gap by mutableStateOf<Gap?>(null)
    private var fingerY = 0f
    var listCoords: LayoutCoordinates? = null

    fun start(id: String) { dragged = id; gap = null }

    fun moveTo(rootPosition: Offset) {
        val coords = listCoords?.takeIf { it.isAttached } ?: return
        fingerY = rootPosition.y - coords.localToRoot(Offset.Zero).y
        aim()
    }

    private fun aim() {
        val blocks = vm.blocks
        val index = HashMap<Any, Int>(blocks.size).apply { blocks.forEachIndexed { i, b -> put(b.id, i) } }
        val info = list.layoutInfo
        // `offset` zählt ab dem Inhalt, der Finger ab der Oberkante der Liste.
        val y = fingerY + info.viewportStartOffset
        val rows = info.visibleItemsInfo.filter { it.key in index }
        val row = rows.firstOrNull { y < it.offset + it.size } ?: rows.lastOrNull() ?: return
        val at = index.getValue(row.key) + if (y < row.offset + row.size / 2f) 0 else 1
        gap = Gap(blocks.getOrNull(at)?.id)
    }

    fun drop() {
        val id = dragged
        val to = gap
        end()
        if (id != null && to != null) vm.run(MdCommand.Place(id, to.before), moveFocus = false)
    }

    fun end() { dragged = null; gap = null }

    /** Scrollt mit, solange der Finger am oberen oder unteren Rand steht. */
    suspend fun scrollAtEdges(edgePx: Float) {
        while (true) {
            withFrameNanos { }
            if (gap == null) continue
            val height = list.layoutInfo.viewportSize.height
            val past = when {
                fingerY < edgePx -> fingerY - edgePx
                fingerY > height - edgePx -> fingerY - (height - edgePx)
                else -> continue
            }
            if (list.dispatchRawDelta((past / edgePx).coerceIn(-1.5f, 1.5f) * edgePx / 5) != 0f) aim()
        }
    }

    /** Einfügelinie über [id] oder, beim letzten Block, darunter. Liest den Zustand erst beim Zeichnen. */
    fun line(id: String, last: Boolean, color: Color): Modifier = Modifier.drawWithContent {
        drawContent()
        val to = gap ?: return@drawWithContent
        val h = 2.dp.toPx()
        val x = GUTTER.toPx()
        if (to.before == id) drawRect(color, Offset(x, 0f), Size(size.width - x, h))
        else if (last && to.before == null) drawRect(color, Offset(x, size.height - h), Size(size.width - x, h))
    }

    /** Der gezogene Block wird blass (`.blk.dragging`). */
    fun fade(id: String): Modifier = if (dragged == id) Modifier.alpha(0.4f) else Modifier
}

@Composable
internal fun rememberBlockDrag(vm: EditorViewModel, list: LazyListState): BlockDrag {
    val drag = remember(vm, list) { BlockDrag(vm, list) }
    val edge = with(LocalDensity.current) { EDGE.toPx() }
    if (drag.dragged != null) LaunchedEffect(drag, edge) { drag.scrollAtEdges(edge) }
    return drag
}

/** Merkt sich, wo die Liste liegt (Ziel für [BlockDrag.moveTo]). */
internal fun Modifier.dragArea(drag: BlockDrag): Modifier = onGloballyPositioned { drag.listCoords = it }

/**
 * Griff zum Ziehen von Block [id]. Mit [direct] startet das Ziehen sofort, sonst erst nach langem Drücken, damit
 * ein Wischen über einen unsichtbaren Griff weiter scrollt.
 */
@Composable
internal fun Modifier.dragHandle(drag: BlockDrag, id: String, direct: Boolean): Modifier {
    val haptic = LocalHapticFeedback.current
    // Die Liste baut Zeilen außer Sicht ab und bräche damit die Geste ab; die gezogene Zeile bleibt deshalb stehen.
    val row = LocalPinnableContainer.current
    val spot = remember { arrayOfNulls<LayoutCoordinates>(1) }
    return onPlaced { spot[0] = it }.pointerInput(drag, id, direct) {
        var pin: androidx.compose.ui.layout.PinnableContainer.PinnedHandle? = null
        val start = { _: Offset ->
            pin = row?.pin()
            haptic.performHapticFeedback(HapticFeedbackType.LongPress)
            drag.start(id)
        }
        val finish = { pin?.release(); pin = null }
        val move = { change: PointerInputChange, _: Offset ->
            change.consume()
            spot[0]?.takeIf { it.isAttached }?.let { drag.moveTo(it.localToRoot(change.position)) }
            Unit
        }
        val stop = { drag.drop(); finish() }
        val cancel = { drag.end(); finish() }
        try {
            if (direct) detectDragGestures(start, stop, cancel, move)
            else detectDragGesturesAfterLongPress(start, stop, cancel, move)
        } finally {
            // Block während der Geste verschwunden (Sync) oder Seite verlassen.
            if (pin != null) cancel()
        }
    }
}
