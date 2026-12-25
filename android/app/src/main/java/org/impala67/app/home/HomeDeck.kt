package org.impala67.app.home

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.R
import org.impala67.app.ui.components.EaseOut
import org.impala67.app.ui.components.TintButton
import org.impala67.app.ui.components.TintLabel
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Literata
import org.impala67.app.ui.theme.LocalAppearance
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.HomeRecall

/** Karteikarten (`.hv-deck`): Wendekarte „Weißt du's noch?“ und darunter, was heute fällig ist. */
@Composable
fun HomeDeck(s: HomeState, height: Dp, windowHeight: Dp, onStudy: () -> Unit, modifier: Modifier = Modifier) {
    val recall = s.recall
    if (recall == null) {
        DueRow(s, alone = true, onStudy, modifier.heightIn(min = height))
        return
    }
    Column(modifier.height(height), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        FlipCard(recall, windowHeight, Modifier.weight(1f).fillMaxWidth())
        DueRow(s, alone = false, onStudy, Modifier.fillMaxWidth())
    }
}

/** `.hv-flip`: Frage vorn, Antwort hinten; nur zum Aufdecken, der Lernplan bleibt unberührt. */
@Composable
private fun FlipCard(recall: HomeRecall, windowHeight: Dp, modifier: Modifier) {
    val c = Impala.colors
    var back by rememberSaveable(recall.cardId) { mutableStateOf(false) }
    val still = LocalAppearance.current.reduceMotion
    val turn by animateFloatAsState(if (back) 180f else 0f, if (still) snap() else tween(450, easing = EaseOut), label = "flip")
    val shape = RoundedCornerShape(Radius.xl)
    val label = if (back) "Frage zeigen" else "Antwort zeigen"
    Box(modifier.clickable(remember { MutableInteractionSource() }, null, onClickLabel = label, role = Role.Button) { back = !back }) {
        // Kante der zweiten Karte darunter
        Box(Modifier.fillMaxSize().padding(top = 5.dp).background(c.panel, shape).border(1.dp, c.edgeSoft, shape))
        val showBack = turn > 90f
        Box(
            Modifier.fillMaxSize().padding(bottom = 5.dp)
                .graphicsLayer { rotationX = turn; cameraDistance = 12f * density }
                .clip(shape).background(c.panel).border(1.dp, c.edgeSoft, shape)
                .graphicsLayer { rotationX = if (showBack) 180f else 0f }
                .padding(if (LocalAppearance.current.compact) Space.s4 else 24.dp, if (LocalAppearance.current.compact) Space.s3 else Space.s5),
        ) {
            if (showBack) Column(verticalArrangement = Arrangement.spacedBy(Space.s2)) {
                Small("Antwort")
                Question(recall.answer, (windowHeight.value * 0.023f).coerceIn(16f, 20f), 7)
            } else Column(Modifier.fillMaxSize(), Arrangement.SpaceBetween) {
                Small("Weißt du's noch?")
                Question(recall.question, (windowHeight.value * 0.029f).coerceIn(17f, 26f), 5)
                Small("Zum Umdrehen tippen")
            }
        }
    }
}

@Composable
private fun Question(text: String, size: Float, lines: Int) = Text(
    text, color = Impala.colors.text, maxLines = lines, overflow = TextOverflow.Ellipsis,
    style = TextStyle(fontFamily = Literata, fontWeight = FontWeight.Medium, fontSize = size.sp, lineHeight = (size * 1.35f).sp),
)

/** `.hv-due`: fällige Karten mit „Lernen“, alles gelernt oder noch keine Karten. [alone]: ohne Wendekarte darüber. */
@Composable
private fun DueRow(s: HomeState, alone: Boolean, onStudy: () -> Unit, modifier: Modifier) {
    val c = Impala.colors
    val color = when {
        s.open > 0 -> c.tint2
        s.hasCards -> c.successPanel
        else -> c.text.copy(alpha = 0.06f)
    }
    val label: @Composable () -> Unit = {
        when {
            s.open > 0 -> { Big("${s.open} " + if (s.open == 1) "Karte" else "Karten"); Note("etwa ${s.openMin} Min") }
            s.hasCards -> {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s1_5)) {
                    Icon(painterResource(R.drawable.ic_i_check), null, Modifier.size(18.dp), tint = c.success)
                    Text("Alles gelernt", fontSize = 21.sp, fontWeight = FontWeight.SemiBold, color = c.success, maxLines = 1)
                }
                Note("Morgen geht's weiter")
            }
            else -> Big("Keine Karten")
        }
    }
    val button: @Composable () -> Unit = {
        when {
            s.open > 0 -> Button(onStudy, Modifier.heightIn(min = 44.dp)) { Text("Lernen", fontSize = TextSize.base, fontWeight = FontWeight.SemiBold) }
            !s.hasCards -> TintButton(onStudy) { TintLabel("Karten anlegen") }
        }
    }
    val box = modifier.clip(RoundedCornerShape(Radius.xl)).background(color)
    if (alone) {
        Column(
            box.fillMaxWidth().padding(24.dp, Space.s5),
            Arrangement.spacedBy(Space.s1, Alignment.CenterVertically), Alignment.CenterHorizontally,
        ) { label(); Spacer(Modifier.height(Space.s2)); button() }
        return
    }
    Row(
        box.heightIn(min = 68.dp).padding(start = 24.dp, end = 14.dp, top = 12.dp, bottom = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(Space.s3), verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(Modifier.weight(1f), Arrangement.spacedBy(Space.s2), Alignment.CenterVertically) { label() }
        button()
    }
}

@Composable
private fun Big(text: String) = Text(text, fontSize = 21.sp, fontWeight = FontWeight.SemiBold, color = Impala.colors.text, maxLines = 1)

@Composable
private fun Note(text: String) = Text(text, fontSize = TextSize.sm, color = Impala.colors.text2, maxLines = 2, overflow = TextOverflow.Ellipsis)

@Composable
internal fun Small(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier, fontSize = TextSize.xs, color = Impala.colors.text2, maxLines = 1, overflow = TextOverflow.Ellipsis)
