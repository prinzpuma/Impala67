package org.impala67.app.ui.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.layout.LocalPinnableContainer

/**
 * Hält einen Listeneintrag am Leben, solange [dragging] gilt. Beim Ziehen rollt die Liste am Rand mit; ohne das
 * entfernte sie den gezogenen Eintrag, sobald er aus dem Bild rollt, und mit ihm die laufende Geste.
 */
@Composable
fun KeepInList(dragging: Boolean) {
    val container = LocalPinnableContainer.current
    if (dragging && container != null) DisposableEffect(container) {
        val handle = container.pin()
        onDispose { handle.release() }
    }
}
