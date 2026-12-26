package org.impala67.app.ui.shell

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.SnackbarData
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarVisuals
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize

/** Ton einer App-weiten Meldung (wie `U.toast` in der PWA). */
enum class ToastTone { Info, Success, Warn, Error }

/** Daten einer Meldung inklusive Farbton für [ImpalaSnackbar]. */
class ImpalaSnackbarVisuals(
    override val message: String,
    override val actionLabel: String? = null,
    override val withDismissAction: Boolean = false,
    override val duration: SnackbarDuration = SnackbarDuration.Short,
    val tone: ToastTone = ToastTone.Info,
) : SnackbarVisuals

// funktion: shell.toasts
/** Farbige Meldung im Stil von `.toast` der PWA, optional mit Aktionsknopf (z. B. „Rückgängig“). */
@Composable
fun ImpalaSnackbar(data: SnackbarData) {
    val c = Impala.colors
    val tone = (data.visuals as? ImpalaSnackbarVisuals)?.tone ?: ToastTone.Info
    val dotColor = when (tone) {
        ToastTone.Success -> c.success
        ToastTone.Warn -> c.warn
        ToastTone.Error -> c.danger
        ToastTone.Info -> c.text2
    }
    val borderColor = when (tone) {
        ToastTone.Success -> c.success.copy(alpha = 0.45f)
        ToastTone.Warn -> c.warn.copy(alpha = 0.45f)
        ToastTone.Error -> c.danger.copy(alpha = 0.50f)
        ToastTone.Info -> c.edge
    }
    val actionLabel = data.visuals.actionLabel
    val shape = RoundedCornerShape(Radius.lg)
    Row(
        modifier = Modifier
            .padding(horizontal = Space.s4, vertical = Space.s3)
            .widthIn(max = 480.dp)
            .shadow(6.dp, shape)
            .background(c.menu, shape)
            .border(1.dp, borderColor, shape)
            .padding(
                start = Space.s4,
                top = Space.s2,
                end = if (actionLabel != null) Space.s2 else Space.s4,
                bottom = Space.s2,
            ),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.s2),
    ) {
        Box(
            Modifier
                .size(8.dp)
                .clip(CircleShape)
                .background(dotColor),
        )
        Text(
            text = data.visuals.message,
            color = c.text,
            fontSize = TextSize.base,
            modifier = Modifier
                .weight(1f, fill = false)
                .padding(vertical = 2.dp),
        )
        if (actionLabel != null) {
            TextButton(
                onClick = { data.performAction() },
                colors = ButtonDefaults.textButtonColors(contentColor = c.accent),
                contentPadding = PaddingValues(horizontal = Space.s2, vertical = Space.s1),
            ) {
                Text(
                    text = actionLabel,
                    fontSize = TextSize.base,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        }
    }
}
