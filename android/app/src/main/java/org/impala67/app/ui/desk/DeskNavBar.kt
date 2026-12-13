package org.impala67.app.ui.desk

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.LocalAppearance

/** Ein Symbol der Bereichsleiste: Icon-Ressource und Name (Bedienungshilfe statt sichtbarem Text). */
data class NavItem(val icon: Int, val label: String)

/** Maße der Leiste; Kompakt etwas kleiner (`--topbar-tab-w` in nav.css). */
private class NavMetrics(val w: Int, val h: Int, val icon: Int)

@Composable
private fun navMetrics() = if (Impala.appearance.compact) NavMetrics(40, 32, 17) else NavMetrics(44, 36, 18)

private const val GAP = 2
private const val PAD = 3

/**
 * Home · Chat · Karten als Icon-Leiste (`.topbar-tabs` in nav.css) im Material-Stil: runde Kapsel,
 * die getönte Markierung gleitet federnd zum gewählten Symbol (`.topbar-pill`). Genau eines ist aktiv.
 */
// funktion: shell.bereichsleiste
@Composable
fun DeskNavBar(items: List<NavItem>, selected: Int, onSelect: (Int) -> Unit) {
    val c = Impala.colors
    val m = navMetrics()
    val still = LocalAppearance.current.reduceMotion
    val x by animateDpAsState(
        ((m.w + GAP) * selected).dp,
        if (still) snap() else spring(dampingRatio = 0.72f, stiffness = Spring.StiffnessMediumLow),
        label = "navPill",
    )
    Box(Modifier.clip(CircleShape).background(c.surfaceSubtle).border(1.dp, c.edgeSoft, CircleShape).padding(PAD.dp)) {
        Box(Modifier.offset(x = x).size(m.w.dp, m.h.dp).clip(CircleShape).background(c.accent.copy(alpha = 0.16f)))
        Row(Modifier.selectableGroup(), horizontalArrangement = Arrangement.spacedBy(GAP.dp)) {
            items.forEachIndexed { i, item ->
                val active = i == selected
                val tint by animateColorAsState(if (active) c.accent else c.text2, label = "navTint")
                Box(
                    Modifier.size(m.w.dp, m.h.dp).clip(CircleShape)
                        .selectable(selected = active, role = Role.Tab) { onSelect(i) },
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(painterResource(item.icon), item.label, Modifier.size(m.icon.dp), tint = tint)
                }
            }
        }
    }
}

/** Suchtaste als passende Einzel-Kapsel neben der Leiste (`#btnSearchToggle`). */
@Composable
fun DeskNavButton(item: NavItem, onClick: () -> Unit) {
    val c = Impala.colors
    val m = navMetrics()
    val d = (m.h + 2 * PAD + 2).dp
    Box(
        Modifier.size(d).clip(CircleShape).background(c.surfaceSubtle).border(1.dp, c.edgeSoft, CircleShape)
            .clickable(role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(item.icon), item.label, Modifier.size(m.icon.dp), tint = c.text2)
    }
}
