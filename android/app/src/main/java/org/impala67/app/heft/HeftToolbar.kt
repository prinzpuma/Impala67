package org.impala67.app.heft

import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.impala67.app.R
import org.impala67.app.ui.components.pressScale
import org.impala67.app.ui.theme.Impala
import kotlin.math.roundToInt

/** Kapsel der Werkzeugleiste (`.heft-pill`, radius-lg) und Knöpfe darin (radius-md) – konzentrisch gerundet. */
private val CapsuleShape = RoundedCornerShape(18.dp)
internal val ButtonShape = RoundedCornerShape(12.dp)

/** Halten des Radierer-Knopfs (heft.js `onHostPointerDown`): ab 380 ms vorübergehend radieren. */
private const val ERASER_HOLD_MS = 380L

/**
 * Schwebende Fläche der Heft-Leisten (`.heft-pill`, `.heft-tray`, `.heft-corner`, `.heft-lasso-bar`):
 * Menüfläche, 1-px-Rand und weicher Schatten (`--elev-2`).
 */
fun Modifier.heftFloat(shape: Shape = CircleShape, border: Boolean = true): Modifier = composed {
    val c = Impala.colors
    shadow(12.dp, shape, ambientColor = Color.Black.copy(alpha = 0.18f), spotColor = Color.Black.copy(alpha = 0.32f))
        .clip(shape)
        .background(c.menu)
        .border(1.dp, if (border) c.edge else c.edgeSoft, shape)
}

/** Durchmesser des Farbpunkts für eine Strichdicke (heft-toolbar-ui.js `dotPx`). */
internal fun dotDp(size: Double): Dp = (2 + size * 1.6).coerceIn(4.0, 12.0).roundToInt().dp

/**
 * Werkzeugleiste oben mittig (heft-toolbar-ui.js `toolbarHtml`); die Optionsleiste schwebt
 * als [HeftTray] darunter: drei Stift-Favoriten und Marker | Radierer (halten = kurz radieren) | Lasso, Laser | Bilder (Menü) |
 * Rückgängig, Wiederholen | Einklappen. Ein zweiter Tipp auf das aktive Werkzeug öffnet die Optionen.
 */
@Composable
fun HeftToolbar(vm: HeftViewModel, media: HeftMediaActions, modifier: Modifier = Modifier) {
    val motion = MaterialTheme.motionScheme
    AnimatedContent(
        targetState = vm.tools.collapsed,
        modifier = modifier,
        transitionSpec = {
            (fadeIn(motion.defaultEffectsSpec()) + scaleIn(initialScale = 0.9f))
                .togetherWith(fadeOut(motion.fastEffectsSpec()) + scaleOut(targetScale = 0.9f))
        },
        contentAlignment = Alignment.TopCenter,
        label = "heft-toolbar",
    ) { collapsed ->
        if (collapsed) MiniCapsule(vm) else FullCapsule(vm, media)
    }
}

@Composable
private fun FullCapsule(vm: HeftViewModel, media: HeftMediaActions) {
    val t = vm.tools
    val btn = 36.dp
    Row(
        Modifier.heftFloat(CapsuleShape).horizontalScroll(rememberScrollState()).padding(5.dp),
        Arrangement.spacedBy(2.dp),
        Alignment.CenterVertically,
    ) {
        t.pens.forEachIndexed { i, pen ->
            val on = t.tool == HeftTool.PEN && t.penSlot == i
            ToolButton(
                R.drawable.ic_i_pen_tool, "Stift ${i + 1}" + if (on) " – nochmal tippen für Farbe und Dicke" else "",
                btn, active = on, open = on && t.expanded, onClick = { vm.selectTool(HeftTool.PEN, i) },
            ) {
                PenDot(HeftPalette.color(pen.color), dotDp(pen.size), Modifier.align(Alignment.BottomEnd).padding(3.dp))
            }
        }
        val marker = t.tool == HeftTool.MARKER
        ToolButton(R.drawable.ic_i_marker, "Marker", btn, active = marker, open = marker && t.expanded, onClick = { vm.selectTool(HeftTool.MARKER) }) {
            // Marker schreibt in der aktuellen Farbe: kleiner Balken darunter.
            Box(
                Modifier.align(Alignment.BottomCenter).padding(bottom = 4.dp).width(14.dp).height(3.dp).clip(CircleShape)
                    .background(HeftPalette.color(t.color).copy(alpha = 0.55f)),
            )
        }
        Sep()
        val eraser = t.tool == HeftTool.ERASER
        ToolButton(
            R.drawable.ic_i_eraser, "Radierer (halten: kurz radieren)", btn, active = eraser, open = eraser && t.expanded,
            onClick = { vm.selectTool(HeftTool.ERASER) }, onHold = vm::holdEraser,
        )
        Sep()
        ToolButton(R.drawable.ic_i_lasso, "Lasso — Striche auswählen", btn, active = t.tool == HeftTool.LASSO, onClick = { vm.selectTool(HeftTool.LASSO) })
        ToolButton(
            R.drawable.ic_i_laser, "Laserpointer — nicht speichern", btn, active = t.tool == HeftTool.LASER,
            danger = true, onClick = { vm.selectTool(HeftTool.LASER) },
        )
        Sep()
        var imgMenu by remember { mutableStateOf(false) }
        Box {
            ToolButton(
                R.drawable.ic_i_image, "Bilder einfügen oder bearbeiten", btn,
                active = imgMenu, open = imgMenu, onClick = { imgMenu = true },
            )
            HeftImageMenu(imgMenu, { imgMenu = false }, vm, media)
        }
        Sep()
        ToolButton(R.drawable.ic_i_undo, "Rückgängig", btn, enabled = vm.canUndo, onClick = vm::undo)
        ToolButton(R.drawable.ic_i_redo, "Wiederholen", btn, enabled = vm.canRedo, onClick = vm::redo)
        Sep()
        ToolButton(R.drawable.ic_i_chevron_down, "Leiste einklappen — mehr Platz zum Schreiben", btn, onClick = vm::toggleCollapsed)
    }
}

/** Eingeklappt (`.heft-pill-min`): Werkzeug-Icon mit Farbpunkt und Chevron; Tipp klappt aus. */
@Composable
private fun MiniCapsule(vm: HeftViewModel) {
    val t = vm.tools
    val c = Impala.colors
    val interaction = remember { MutableInteractionSource() }
    Row(
        Modifier.heftFloat(CapsuleShape)
            .pressScale(interaction, 0.96f)
            .clickable(interaction, ripple(), role = Role.Button, onClickLabel = "Werkzeugleiste ausklappen", onClick = vm::toggleCollapsed)
            .padding(horizontal = 12.dp, vertical = 9.dp),
        Arrangement.spacedBy(7.dp),
        Alignment.CenterVertically,
    ) {
        val icon = when (t.tool) {
            HeftTool.MARKER -> R.drawable.ic_i_marker
            HeftTool.ERASER -> R.drawable.ic_i_eraser
            HeftTool.LASSO -> R.drawable.ic_i_lasso
            HeftTool.LASER -> R.drawable.ic_i_laser
            HeftTool.PEN -> R.drawable.ic_i_pen_tool
        }
        Icon(painterResource(icon), null, Modifier.size(18.dp), c.text)
        if (t.tool.writes) {
            Box(Modifier.size(12.dp).clip(CircleShape).background(HeftPalette.color(t.color)).border(1.dp, c.edge, CircleShape))
        }
        Icon(painterResource(R.drawable.ic_i_chevron_down), null, Modifier.size(14.dp).rotate(180f), c.text2)
    }
}

/**
 * `.heft-main`: Knopf der Kapsel; aktiv in Akzent-Tönung (Laser in Rot), offen (Optionen sichtbar)
 * kräftiger. Farben gleiten über das Expressive-MotionScheme, Drücken federt. [onHold] meldet
 * gedrückt halten (ab 380 ms) und Loslassen; ein Tipp nach dem Halten zählt nicht.
 */
@Composable
private fun ToolButton(
    @DrawableRes icon: Int,
    label: String,
    size: Dp,
    active: Boolean = false,
    open: Boolean = false,
    enabled: Boolean = true,
    danger: Boolean = false,
    onClick: () -> Unit,
    onHold: ((Boolean) -> Unit)? = null,
    extra: @Composable BoxScope.() -> Unit = {},
) {
    val c = Impala.colors
    val hue = if (danger) c.danger else c.accent
    val bg by animateColorAsState(
        when {
            open -> hue.copy(alpha = 0.24f)
            active -> hue.copy(alpha = 0.14f)
            else -> Color.Transparent
        },
        MaterialTheme.motionScheme.defaultEffectsSpec(), label = "tool-bg",
    )
    val tint by animateColorAsState(if (active) hue else c.text2, MaterialTheme.motionScheme.defaultEffectsSpec(), label = "tool-tint")
    val interaction = remember { MutableInteractionSource() }
    val click by rememberUpdatedState(onClick)
    val hold by rememberUpdatedState(onHold)
    val base = Modifier.size(size).alpha(if (enabled) 1f else 0.35f).pressScale(interaction, 0.92f).clip(ButtonShape).background(bg)
    val input = if (onHold == null) {
        Modifier.clickable(interaction, ripple(), enabled = enabled, role = Role.Button, onClick = onClick).semantics { contentDescription = label }
    } else {
        Modifier
            .semantics {
                role = Role.Button
                contentDescription = label
                onClick { click(); true }
            }
            .pointerInput(Unit) {
                var held = false
                detectTapGestures(
                    onPress = { at ->
                        held = false
                        val press = PressInteraction.Press(at)
                        interaction.emit(press)
                        try {
                            coroutineScope {
                                val timer = launch { delay(ERASER_HOLD_MS); held = true; hold?.invoke(true) }
                                tryAwaitRelease()
                                timer.cancel()
                            }
                        } finally {
                            interaction.tryEmit(PressInteraction.Release(press))
                            if (held) hold?.invoke(false)
                        }
                    },
                    onTap = { if (!held) click() },
                )
            }
    }
    Box(base.then(input), Alignment.Center) {
        Icon(painterResource(icon), null, Modifier.size(19.dp), tint)
        extra()
    }
}

/** `.heft-sep`: feiner senkrechter Trenner. */
@Composable
private fun Sep() {
    Box(Modifier.padding(horizontal = 4.dp).width(1.dp).height(18.dp).background(Impala.colors.edge))
}

/** `.heft-penfav-dot`: Farbpunkt in Stiftdicke mit Ring in Menüfarbe. */
@Composable
private fun PenDot(color: Color, d: Dp, modifier: Modifier) {
    val c = Impala.colors
    Box(
        modifier.size(d + 4.dp).clip(CircleShape).background(c.menu).padding(1.5.dp)
            .clip(CircleShape).background(color),
    )
}
