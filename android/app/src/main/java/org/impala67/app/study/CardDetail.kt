package org.impala67.app.study

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Literata
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.CardStage
import kotlin.math.roundToInt

private fun factsText(b: BrowserCard): String {
    if (b.card.reps == 0u) return "Noch nie gelernt"
    val parts = mutableListOf("${b.card.reps}-mal gelernt")
    if (b.lapses > 0) parts += "${b.lapses}-mal vergessen"
    if (b.card.stage == CardStage.REVIEW) {
        val days = maxOf(1, b.stability.roundToInt())
        parts += "Abstand $days " + if (days == 1) "Tag" else "Tage"
    }
    return parts.joinToString(", ")
}

/** Gewählte Karte (`.kk-det`): Frage, Antwort, Lernstand und Aktionen. */
@Composable
fun CardDetail(store: ImpalaStore, b: BrowserCard, onEdit: () -> Unit, onSuspend: () -> Unit, onTrash: () -> Unit, modifier: Modifier = Modifier) {
    val c = Impala.colors
    Column(modifier) {
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(Space.s6), verticalArrangement = Arrangement.spacedBy(Space.s4)) {
            CardContent(b.card.front, store, style = TextStyle(fontFamily = Literata, fontSize = 21.sp, lineHeight = 29.sp, fontWeight = FontWeight.SemiBold))
            HorizontalDivider(color = c.edgeSoft)
            CardContent(b.card.back, store, style = TextStyle(fontFamily = Literata, fontSize = 16.sp, lineHeight = 25.sp))
        }
        Row(Modifier.fillMaxWidth().padding(start = Space.s6, end = Space.s2, bottom = Space.s2), verticalAlignment = Alignment.CenterVertically) {
            Text(factsText(b), Modifier.weight(1f), fontSize = TextSize.sm, color = c.text2)
            DetailButton(R.drawable.ic_i_pen, "Bearbeiten", onEdit)
            DetailButton(if (b.card.suspended) R.drawable.ic_i_play else R.drawable.ic_i_pause, if (b.card.suspended) "Wieder lernen" else "Aussetzen", onSuspend)
            DetailButton(R.drawable.ic_i_trash, "In den Papierkorb", onTrash)
        }
    }
}

@Composable
private fun DetailButton(icon: Int, label: String, onClick: () -> Unit) {
    IconButton(onClick, Modifier.size(48.dp)) {
        Icon(painterResource(icon), label, Modifier.size(18.dp), tint = Impala.colors.text2)
    }
}
