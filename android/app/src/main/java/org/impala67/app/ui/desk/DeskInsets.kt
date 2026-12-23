package org.impala67.app.ui.desk

import android.view.View
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.core.view.ViewCompat

/** Kopf- und Fußbereich mit festen Knöpfen (Bereichsleiste, ☰, Tabs): Hier darf kein Kamera-Loch liegen. */
private val CornerZone = 72.dp

/** Höher als das ist es kein Loch mehr, sondern eine Notch. */
private val HoleMax = 64.dp

/**
 * Stört das Kamera-Loch seitlich (Telefon quer)? Mittig an der Kante verdeckt es fast nichts, ein Einzug über die
 * ganze Höhe kostet dagegen viel Breite. Ausgewichen wird nur einem Loch in der Ecke und einer Notch.
 */
@Composable
fun ignoresSideCutout(): Boolean {
    val density = LocalDensity.current
    val dir = LocalLayoutDirection.current
    val cutout = WindowInsets.displayCutout
    // Liest die Einzüge und rechnet damit beim Drehen neu.
    if (cutout.getLeft(density, dir) == 0 && cutout.getRight(density, dir) == 0) return false
    val view: View = LocalView.current
    val rects = ViewCompat.getRootWindowInsets(view)?.displayCutout?.boundingRects.orEmpty()
    val height = view.rootView.height
    if (rects.isEmpty() || height == 0) return false
    return with(density) {
        rects.all { it.height() <= HoleMax.toPx() && it.top >= CornerZone.toPx() && it.bottom <= height - CornerZone.toPx() }
    }
}

/** Wie `safeDrawing`, aber ohne seitlichen Einzug neben einem mittigen Kamera-Loch ([ignoresSideCutout]). */
@Composable
fun appSafeInsets(): WindowInsets =
    if (ignoresSideCutout()) WindowInsets.systemBars.union(WindowInsets.ime).union(WindowInsets.displayCutout.only(WindowInsetsSides.Vertical))
    else WindowInsets.safeDrawing
