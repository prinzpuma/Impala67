package org.impala67.app.study

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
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
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.PracticeKind

/** Wie das Lernen beginnt: Stapel (`null`: alle), „Mit eigenen Worten“ oder eine Runde außer der Reihe. */
data class StudyStart(val deck: String?, val feynman: Boolean = false, val practice: PracticeKind? = null)

/** „Noch 10“: höchstens so viele, wie noch warten. */
fun moreText(waiting: Int) = "Noch ${minOf(waiting, 10)}"

// funktion: lernen.karten-wiederholen
/**
 * „Lernen“ mit den weiteren Lernarten hinter dem Pfeil (`studyButton` in anki-overview.js). Ist nichts mehr
 * offen, steht dort „Noch 10“ ([more] Karten warten über der Tagesportion) oder nur „Üben“.
 */
@Composable
fun StudyButton(deck: String?, open: Boolean, learned: Int, total: Int, more: Int, onStart: (StudyStart) -> Unit, onMore: () -> Unit) {
    if (total == 0) return
    val c = Impala.colors
    var menu by remember { mutableStateOf(false) }
    val ink = if (open) c.onAccent else c.text
    val label = if (open) "Lernen" else if (more > 0) moreText(more) else null
    Row(
        Modifier.clip(RoundedCornerShape(Radius.md)).background(if (open) c.accent else c.text.copy(alpha = 0.09f)),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (label != null) {
            Box(
                Modifier.clickable { if (open) onStart(StudyStart(deck)) else onMore() }.defaultMinSize(minHeight = 48.dp).padding(start = 22.dp, end = 10.dp),
                contentAlignment = Alignment.Center,
            ) { Text(label, fontSize = TextSize.md, fontWeight = FontWeight.SemiBold, color = ink) }
        }
        Box {
            Row(
                Modifier.clickable(onClickLabel = "Weitere Lernarten") { menu = true }.defaultMinSize(minWidth = 48.dp, minHeight = 48.dp)
                    .padding(start = if (label == null) 22.dp else 16.dp, end = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (label == null) Text("Üben", Modifier.padding(end = 8.dp), fontSize = TextSize.md, fontWeight = FontWeight.SemiBold, color = ink)
                Icon(painterResource(R.drawable.ic_i_chevron_down), "Weitere Lernarten", Modifier.size(16.dp), tint = ink)
            }
            DropdownMenu(menu, { menu = false }, shape = MaterialTheme.shapes.large) {
                @Composable
                fun item(text: String, hint: String, icon: Int, start: StudyStart) = DropdownMenuItem(
                    text = {
                        Column {
                            Text(text)
                            Text(hint, fontSize = TextSize.xs, color = c.text2)
                        }
                    },
                    leadingIcon = { Icon(painterResource(icon), null, Modifier.size(18.dp), tint = c.text2) },
                    onClick = { menu = false; onStart(start) },
                )
                if (open) item("Mit eigenen Worten", "Erst erklären, dann prüft die KI", R.drawable.ic_i_explain, StudyStart(deck, feynman = true))
                if (learned > 0) item("Heute Gelerntes", "${cardsText(learned)} noch einmal", R.drawable.ic_i_rotate, StudyStart(deck, practice = PracticeKind.LEARNED_TODAY))
                item("Alle Karten", "${cardsText(total)}, egal wann sie dran sind", R.drawable.ic_i_cards, StudyStart(deck, practice = PracticeKind.ALL))
            }
        }
    }
}
