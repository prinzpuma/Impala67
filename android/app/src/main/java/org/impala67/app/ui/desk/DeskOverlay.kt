package org.impala67.app.ui.desk

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.dp

/** Platz unter Listen, damit sich ihre letzte Zeile über den KI-Knopf (42 dp, 22 dp vom Rand) schieben lässt. */
internal val AiButtonSpace = 72.dp

/** Unter dieser Fensterbreite (Telefon hochkant) passen Seitenleiste und KI-Panel nicht neben den Inhalt. */
private const val NARROW_MAX_WIDTH_DP = 600

/** Darunter (Telefon quer, kleines Tablet) bliebe zwischen Seitenleiste und KI-Panel zu wenig Platz für den Inhalt. */
private const val BOTH_PANELS_MIN_WIDTH_DP = 1000

/** Passen Seitenleiste und KI-Panel gleichzeitig neben den Inhalt? Sonst weicht die Seitenleiste dem KI-Panel. */
@Composable
fun fitsBothPanels(): Boolean = LocalConfiguration.current.screenWidthDp >= BOTH_PANELS_MIN_WIDTH_DP

/** Schmales Fenster: gleiches Layout, aber Seitenleiste und KI-Panel liegen über dem Inhalt ([DeskOverlay]). */
@Composable
fun isNarrowWindow(): Boolean = LocalConfiguration.current.screenWidthDp < NARROW_MAX_WIDTH_DP

/**
 * Spalte, die im schmalen Fenster über den Inhalt gleitet: [fromStart] = von links (Seitenleiste), sonst von
 * rechts (KI-Panel). Tipp auf die abgedunkelte Fläche und „Zurück“ schließen.
 */
@Composable
fun BoxScope.DeskOverlay(open: Boolean, fromStart: Boolean, onClose: () -> Unit, content: @Composable () -> Unit) {
    val motion = MaterialTheme.motionScheme
    AnimatedVisibility(open, Modifier.matchParentSize(), enter = fadeIn(motion.defaultEffectsSpec()), exit = fadeOut(motion.fastEffectsSpec()), label = "desk-scrim") {
        Box(
            Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.45f))
                .clickable(interactionSource = null, indication = null, onClickLabel = "Schließen", onClick = onClose),
        )
    }
    AnimatedVisibility(
        open,
        Modifier.align(if (fromStart) Alignment.CenterStart else Alignment.CenterEnd),
        enter = slideInHorizontally(motion.defaultSpatialSpec()) { if (fromStart) -it else it },
        exit = slideOutHorizontally(motion.fastSpatialSpec()) { if (fromStart) -it else it },
        label = "desk-overlay",
    ) {
        // Erst beim Öffnen angemeldet und damit vor der Navigation an der Reihe.
        if (open) BackHandler(onBack = onClose)
        content()
    }
}
