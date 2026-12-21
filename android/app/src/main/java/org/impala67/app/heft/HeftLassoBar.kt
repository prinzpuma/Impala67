package org.impala67.app.heft

import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.TextSize

private class LassoBarMetrics(
    val padH: Dp,
    val padV: Dp,
    val gap: Dp,
    val btnH: Dp,
    val btnPadH: Dp,
    val dotCell: Dp,
    val dotSize: Dp,
)

@Composable
private fun lassoBarMetrics() = if (Impala.appearance.compact) {
    LassoBarMetrics(padH = 5.dp, padV = 3.dp, gap = 2.dp, btnH = 30.dp, btnPadH = 8.dp, dotCell = 24.dp, dotSize = 15.dp)
} else {
    LassoBarMetrics(padH = 6.dp, padV = 4.dp, gap = 4.dp, btnH = 34.dp, btnPadH = 10.dp, dotCell = 28.dp, dotSize = 17.dp)
}

/**
 * Aktionsleiste der Lasso-Auswahl (heft-lasso.js `updateLassoBarUI`): Kopieren, Ausschneiden, Duplizieren,
 * Farbe ändern (Farbpunkte aus [HeftPalette]), Einfügen (bei gefüllter Zwischenablage), Löschen, Auswahl
 * aufheben; dieselbe Leiste bekommt eine ausgewählte Form. Handschrift liest die KI (Seitenbild), nicht das Lasso.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun HeftLassoBar(vm: HeftViewModel, onPaste: () -> Unit = {}, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val m = lassoBarMetrics()
    val sel = vm.lasso
    val shape = vm.objSel?.kind == ObjKind.SHAPE
    val canRecolor = !shape && sel != null && (sel.ids.isNotEmpty() || sel.textIds.isNotEmpty())
    val showPaste = !shape && vm.hasClipboard
    if (!shape && sel == null && !showPaste) return

    var paletteOpen by remember(sel?.heftPageId, sel?.ids, sel?.textIds) { mutableStateOf(false) }

    Column(modifier, Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
        AnimatedVisibility(
            visible = canRecolor && paletteOpen,
            enter = fadeIn(MaterialTheme.motionScheme.fastEffectsSpec()),
            exit = fadeOut(MaterialTheme.motionScheme.fastEffectsSpec()),
            label = "heft-lasso-colors",
        ) {
            Row(
                Modifier.heftFloat(CircleShape).horizontalScroll(rememberScrollState()).padding(horizontal = m.padH, vertical = m.padV),
                Arrangement.spacedBy(m.gap),
                Alignment.CenterVertically,
            ) {
                HeftPalette.colors.forEach { css ->
                    LassoColorDot(css, m.dotCell, m.dotSize) {
                        vm.lassoRecolor(css)
                        paletteOpen = false
                    }
                }
            }
        }
        Row(
            Modifier.heftFloat().horizontalScroll(rememberScrollState()).padding(horizontal = m.padH, vertical = m.padV),
            Arrangement.spacedBy(m.gap),
            Alignment.CenterVertically,
        ) {
            if (!shape && sel != null) {
                LassoButton(R.drawable.ic_i_copy, "Kopieren", m, onClick = vm::lassoCopy)
                LassoButton(null, "Ausschneiden", m, onClick = vm::lassoCut)
                LassoButton(R.drawable.ic_i_layers, "Duplizieren", m, onClick = vm::lassoDuplicate)
                if (canRecolor) {
                    LassoIconButton(
                        R.drawable.ic_i_palette, "Farbe ändern", m,
                        active = paletteOpen,
                        onClick = { paletteOpen = !paletteOpen },
                    )
                }
                if (showPaste) {
                    LassoButton(null, "Einfügen", m, onClick = onPaste)
                }
            } else if (shape) {
                LassoButton(R.drawable.ic_i_copy, "Duplizieren", m, onClick = vm::shapeDuplicate)
            } else if (showPaste) {
                LassoButton(null, "Einfügen", m, onClick = onPaste)
            }
            if (shape || sel != null) {
                LassoButton(R.drawable.ic_i_trash, "Löschen", m, onClick = if (shape) vm::removeObject else vm::lassoDelete)
                Icon(
                    painterResource(R.drawable.ic_i_x),
                    "Auswahl aufheben",
                    Modifier.size(m.btnH - 2.dp, m.btnH).clip(CircleShape)
                        .clickable(role = Role.Button, onClick = if (shape) vm::clearObject else vm::clearLasso)
                        .padding(horizontal = 8.dp, vertical = 8.dp),
                    c.text2,
                )
            }
        }
    }
}

@Composable
private fun LassoButton(@DrawableRes icon: Int?, label: String, m: LassoBarMetrics, onClick: () -> Unit) {
    val color = Impala.colors.text
    Row(
        Modifier.height(m.btnH).clip(CircleShape).clickable(role = Role.Button, onClick = onClick).padding(horizontal = m.btnPadH),
        Arrangement.spacedBy(5.dp),
        Alignment.CenterVertically,
    ) {
        if (icon != null) Icon(painterResource(icon), null, Modifier.size(13.dp), color)
        Text(label, color = color, fontSize = TextSize.xs, fontWeight = FontWeight.SemiBold, maxLines = 1)
    }
}

@Composable
private fun LassoIconButton(@DrawableRes icon: Int, label: String, m: LassoBarMetrics, active: Boolean, onClick: () -> Unit) {
    val c = Impala.colors
    val bg = if (active) c.accent.copy(alpha = 0.14f) else Color.Transparent
    val tint = if (active) c.accent else c.text2
    Box(
        Modifier.size(m.btnH).clip(CircleShape).background(bg)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        Alignment.Center,
    ) {
        Icon(painterResource(icon), null, Modifier.size(15.dp), tint)
    }
}

@Composable
private fun LassoColorDot(css: String, cell: Dp, dot: Dp, onClick: () -> Unit) {
    val c = Impala.colors
    Box(
        Modifier.size(cell).clip(CircleShape)
            .clickable(role = Role.Button, onClickLabel = "Farbe ändern", onClick = onClick)
            .semantics { contentDescription = "Farbe $css" },
        Alignment.Center,
    ) {
        Box(
            Modifier.size(dot).clip(CircleShape)
                .background(HeftPalette.color(css))
                .border(1.dp, c.text.copy(alpha = 0.14f), CircleShape),
        )
    }
}
