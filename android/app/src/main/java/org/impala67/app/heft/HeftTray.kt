package org.impala67.app.heft

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.TextSize
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

private val TrayShape = RoundedCornerShape(16.dp)

/** Abstand zu den Rändern des Hefts und Breite der Randzone zum Andocken (heft-toolbar-ui.js `TRAY_DOCK_PX`). */
private val EdgeGap = 8.dp
private val DockZone = 48.dp
private val TrayMaxWidth = 560.dp

/** Innenabstand der Leiste und ihr Griff längs bzw. quer zur Leiste. */
private val PadAlong = 6.dp
private val PadAcross = 5.dp
private val GripAlong = 22.dp
private val GripAcross = 32.dp

private enum class TraySide { LEFT, RIGHT }

/** Verschobene Leiste: linke obere Ecke im Heft und Rand, an dem sie senkrecht angedockt ist. */
private data class TrayPos(val at: Offset, val side: TraySide?)

/** Gilt wie in der PWA (`trayPos` in heft-chrome.js) für die Sitzung und alle Hefte; `null` = unter der Werkzeugleiste. */
private var trayPos by mutableStateOf<TrayPos?>(null)

/**
 * Optionsleiste (`.heft-tray`) in einer Ebene über dem ganzen Heft: anfangs unter der Werkzeugleiste
 * ([home] = deren untere Mitte in Wurzelkoordinaten), am Griff ⠿ frei verschiebbar. Am linken und rechten Rand
 * dockt sie senkrecht an.
 */
// funktion: heft.optionsleiste-verschieben
@Composable
fun HeftTray(vm: HeftViewModel, home: () -> Offset?, modifier: Modifier = Modifier) {
    val t = vm.tools
    var origin by remember { mutableStateOf(Offset.Zero) }
    var width by remember { mutableIntStateOf(0) }
    // Zuletzt gezeichnete Ecke: Dort beginnt das Ziehen, auch wenn die Leiste noch unter den Werkzeugen steht.
    val placed = remember { arrayOf(Offset.Zero) }
    AnimatedVisibility(
        visible = t.expanded && !t.collapsed && t.tool.hasOptions,
        modifier = modifier.fillMaxSize()
            .onGloballyPositioned { origin = it.positionInRoot(); width = it.size.width }
            .layout { measurable, c ->
                val pos = trayPos
                val edge = EdgeGap.roundToPx()
                val y = pos?.at?.y?.roundToInt()
                val room = c.maxHeight - 2 * edge
                val p = measurable.measure(
                    Constraints(
                        maxWidth = min(c.maxWidth - 2 * edge, TrayMaxWidth.roundToPx()).coerceAtLeast(0),
                        // Angedockt reicht sie höchstens bis zum unteren Rand, der Rest scrollt.
                        maxHeight = (if (pos?.side != null && y != null) min(room, c.maxHeight - max(edge, y) - edge).coerceAtLeast(44.dp.roundToPx()) else room).coerceAtLeast(0),
                    ),
                )
                layout(c.maxWidth, c.maxHeight) {
                    val right = max(edge, c.maxWidth - p.width - edge)
                    val bottom = max(edge, c.maxHeight - p.height - edge)
                    val x = when {
                        pos == null -> ((home()?.x ?: (origin.x + c.maxWidth / 2f)) - origin.x - p.width / 2f).roundToInt()
                        pos.side == TraySide.LEFT -> edge
                        pos.side == TraySide.RIGHT -> right
                        else -> pos.at.x.roundToInt()
                    }.coerceIn(edge, right)
                    val top = (y ?: ((home()?.y ?: origin.y) - origin.y + 6.dp.toPx()).roundToInt()).coerceIn(edge, bottom)
                    placed[0] = Offset(x.toFloat(), top.toFloat())
                    p.place(x, top)
                }
            },
        enter = fadeIn(MaterialTheme.motionScheme.defaultEffectsSpec()),
        exit = fadeOut(MaterialTheme.motionScheme.fastEffectsSpec()),
        label = "heft-tray",
    ) {
        val vertical = trayPos?.side != null
        TrayLine(vertical, Modifier.heftFloat(TrayShape).padding(horizontal = if (vertical) PadAcross else PadAlong, vertical = if (vertical) PadAlong else PadAcross)) {
            TrayGrip(vertical, origin = { origin }, width = { width }, placed = { placed[0] })
            // Der Griff liegt außerhalb des Scrollbereichs: Er bleibt immer erreichbar.
            val scroll = rememberScrollState()
            HeftOptions(vm, vertical, if (vertical) Modifier.verticalScroll(scroll) else Modifier.horizontalScroll(scroll))
        }
    }
}

/** Griff ⠿ (`.heft-tray-drag`). [origin]: Ecke der Ebene in Wurzelkoordinaten, [width]: ihre Breite, [placed]: Ecke der Leiste darin. */
@Composable
private fun TrayGrip(vertical: Boolean, origin: () -> Offset, width: () -> Int, placed: () -> Offset) {
    var coords by remember { mutableStateOf<LayoutCoordinates?>(null) }
    Box(
        Modifier.size(if (vertical) GripAcross else GripAlong, if (vertical) GripAlong else GripAcross)
            .onGloballyPositioned { coords = it }
            .pointerInput(Unit) {
                var grab = Offset.Zero
                fun at(p: Offset) = coords?.takeIf { it.isAttached }?.let { it.localToRoot(p) - origin() }
                detectDragGestures(
                    onDragStart = { o ->
                        val p = at(o) ?: return@detectDragGestures
                        grab = p - placed()
                        trayPos = TrayPos(placed(), trayPos?.side)
                    },
                    onDrag = { change, _ ->
                        change.consume()
                        val p = at(change.position) ?: return@detectDragGestures
                        val side = when {
                            p.x < DockZone.toPx() -> TraySide.LEFT
                            p.x > width() - DockZone.toPx() -> TraySide.RIGHT
                            else -> null
                        }
                        if ((side != null) != (trayPos?.side != null)) {
                            // Ausrichtung wechselt: Der Griff bleibt unter dem Finger.
                            val along = (PadAlong + GripAlong / 2).toPx()
                            val across = (PadAcross + GripAcross / 2).toPx()
                            grab = if (side != null) Offset(across, along) else Offset(along, across)
                        }
                        trayPos = TrayPos(p - grab, side)
                    },
                    // Außerhalb losgelassen: die sichtbare, begrenzte Lage gilt.
                    onDragEnd = { trayPos = trayPos?.copy(at = placed()) },
                    onDragCancel = { trayPos = trayPos?.copy(at = placed()) },
                )
            }
            .semantics { contentDescription = "Optionen verschieben" },
        Alignment.Center,
    ) { Text("⠿", color = Impala.colors.text2, fontSize = TextSize.sm) }
}

/**
 * Reihe bzw. Spalte ([vertical]) mit mittig stehenden Kindern. Eigene Anordnung statt `Row`/`Column`: Beim Andocken
 * bleiben die Kinder dieselben, sonst bräche das laufende Ziehen am Griff ab.
 */
@Composable
private fun TrayLine(vertical: Boolean, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Layout(content, modifier) { children, c ->
        val gap = 2.dp.roundToPx()
        var left = if (vertical) c.maxHeight else c.maxWidth
        val items = children.map { m ->
            val p = m.measure(if (vertical) Constraints(maxWidth = c.maxWidth, maxHeight = left) else Constraints(maxWidth = left, maxHeight = c.maxHeight))
            if (left != Constraints.Infinity) left = (left - gap - if (vertical) p.height else p.width).coerceAtLeast(0)
            p
        }
        val along = items.sumOf { if (vertical) it.height else it.width } + gap * max(0, items.size - 1)
        val across = items.maxOfOrNull { if (vertical) it.width else it.height } ?: 0
        layout(if (vertical) across else along, if (vertical) along else across) {
            var at = 0
            items.forEach { p ->
                if (vertical) p.place((across - p.width) / 2, at) else p.place(at, (across - p.height) / 2)
                at += gap + if (vertical) p.height else p.width
            }
        }
    }
}

/**
 * Optionen des aktiven Werkzeugs (`.heft-tray`): Strichstärken als Punkte | Farben | „Nur Stift zeichnet“ /
 * „Finger dürfen zeichnen“; beim Radierer drei Balken (Klein, Mittel, Groß). [vertical]: am Rand angedockt.
 */
@Composable
private fun HeftOptions(vm: HeftViewModel, vertical: Boolean, modifier: Modifier = Modifier) {
    val t = vm.tools
    val cell = 32.dp
    TrayLine(vertical, modifier) {
        if (t.tool == HeftTool.ERASER) {
            HeftPalette.eraser.forEach { (label, value) ->
                SizeButton("Radierer: $label", t.eraserSize == value, cell, { vm.setSize(value) }) { color ->
                    Box(Modifier.width(16.dp).height(maxOf(2, (value / 5).roundToInt()).dp).clip(CircleShape).background(color))
                }
            }
            TraySep(vertical)
            HeftPalette.eraserModes.forEach { (mode, label, hint) ->
                ModeButton(label, hint, t.eraserMode == mode, cell) { vm.setEraserMode(mode) }
            }
        } else {
            val pen = HeftPalette.color(t.color)
            HeftPalette.sizes.forEach { (label, value) ->
                SizeButton("Strich: $label", t.size == value, cell, { vm.setSize(value) }) { _ ->
                    Box(Modifier.size(dotDp(value)).clip(CircleShape).background(pen))
                }
            }
            TraySep(vertical)
            HeftPalette.colors.forEach { css -> Swatch(css, t.color.equals(css, ignoreCase = true), cell) { vm.setColor(css) } }
            TraySep(vertical)
            SizeButton(if (t.onlyPen) "Nur Stift zeichnet" else "Finger dürfen zeichnen", t.onlyPen, cell, vm::toggleOnlyPen) { color ->
                Icon(painterResource(if (t.onlyPen) R.drawable.ic_i_pen else R.drawable.ic_i_hand), null, Modifier.size(17.dp), color)
            }
        }
    }
}

/** `.heft-swatch`: Farbfeld; aktiv größer mit Akzent-Ring und kleiner Lücke. */
@Composable
private fun Swatch(css: String, on: Boolean, cell: Dp, onClick: () -> Unit) {
    val c = Impala.colors
    val ring by animateColorAsState(if (on) c.accent else Color.Transparent, MaterialTheme.motionScheme.defaultEffectsSpec(), label = "ring")
    val scale by animateFloatAsState(if (on) 1f else 0.82f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "swatch")
    Box(
        Modifier.size(cell).clip(CircleShape)
            .clickable(role = Role.Button, onClickLabel = "Farbe") { onClick() }
            .semantics { contentDescription = "Farbe $css" },
        Alignment.Center,
    ) {
        Box(Modifier.size(cell - 4.dp).border(2.dp, ring, CircleShape))
        Box(
            Modifier.size(cell - 10.dp).scale(scale).clip(CircleShape).background(HeftPalette.color(css))
                .border(1.dp, c.text.copy(alpha = 0.12f), CircleShape),
        )
    }
}

/** `.heft-size`: Knopf im Tray; aktiv mit Akzent-Tönung. */
@Composable
private fun SizeButton(label: String, active: Boolean, cell: Dp, onClick: () -> Unit, content: @Composable (Color) -> Unit) {
    val c = Impala.colors
    val bg by animateColorAsState(if (active) c.tint3 else Color.Transparent, MaterialTheme.motionScheme.defaultEffectsSpec(), label = "size-bg")
    Box(
        Modifier.size(cell).clip(ButtonShape).background(bg)
            .clickable(role = Role.Button, onClick = onClick).semantics { contentDescription = label },
        Alignment.Center,
    ) { content(if (active) c.accent else c.text2) }
}

/** `.heft-mode`: Textknopf im Radierer-Menü (Präzise / Strich). */
@Composable
private fun ModeButton(label: String, hint: String, active: Boolean, cell: Dp, onClick: () -> Unit) {
    val c = Impala.colors
    val bg by animateColorAsState(if (active) c.tint3 else Color.Transparent, MaterialTheme.motionScheme.defaultEffectsSpec(), label = "mode-bg")
    Box(
        Modifier.height(cell).clip(ButtonShape).background(bg)
            .clickable(role = Role.Button, onClick = onClick).semantics { contentDescription = hint }
            .padding(horizontal = 8.dp),
        Alignment.Center,
    ) { Text(label, color = if (active) c.accent else c.text2, style = MaterialTheme.typography.labelMedium) }
}

/** `.heft-sep` in der Optionsleiste: Trenner quer zu ihrer Richtung. */
@Composable
private fun TraySep(vertical: Boolean) {
    val color = Impala.colors.surfaceActive
    if (vertical) Box(Modifier.padding(vertical = 4.dp).size(20.dp, 1.dp).background(color))
    else Box(Modifier.padding(horizontal = 4.dp).size(1.dp, 18.dp).background(color))
}
