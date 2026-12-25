package org.impala67.app.home

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.editor.MarkdownView
import org.impala67.app.ui.components.TintButton
import org.impala67.app.ui.components.TintLabel
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Literata
import org.impala67.app.ui.theme.LocalAppearance
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.HomeArticleInfo

/**
 * Tagesartikel (home-article.js), zugeklappt: Themen, Titel und Anriss; gelesen nur ein Hinweis.
 * Geschrieben wird er in der PWA oder auf dem iPad, hier kommt er über den Sync an.
 */
@Composable
fun ArticleTeaser(a: ArticleState, minHeight: Dp, windowHeight: Dp, onOpen: () -> Unit, onHistory: () -> Unit, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val shape = RoundedCornerShape(Radius.xl)
    val box = modifier.clip(shape).background(c.panel).border(1.dp, c.edgeSoft, shape)
    if (a.read) {
        Column(box.fillMaxWidth().padding(horizontal = 24.dp, vertical = Space.s4), Arrangement.Center) {
            Text("Tagesartikel „${a.article.title}“ gelesen.", fontSize = TextSize.sm, lineHeight = TextSize.sm * 1.6f, color = c.text2)
            TextLink("Nochmal lesen", onHistory, Modifier.offset(x = -Space.s2))
        }
        return
    }
    val compact = LocalAppearance.current.compact
    Column(
        box.clickable(onClickLabel = "Weiterlesen", onClick = onOpen).heightIn(min = minHeight)
            .padding(if (compact) Space.s4 else 24.dp, if (compact) Space.s3 else Space.s5),
        verticalArrangement = Arrangement.spacedBy(Space.s1_5),
    ) {
        Small(topics(a.article))
        Title(a.article.title, (windowHeight.value * 0.027f).coerceIn(17f, 24f), 2)
        Text(a.teaser, fontSize = TextSize.sm, lineHeight = TextSize.sm * 1.5f, color = c.text2, maxLines = 3, overflow = TextOverflow.Ellipsis)
        Spacer(Modifier.weight(1f))
        Text("Weiterlesen", fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold, color = c.accent)
    }
}

/** Aufgeklappter Tagesartikel: Lesespalte mit Quellen, „Gelesen“ und Verlauf. */
@Composable
fun ArticleCard(a: ArticleState, onClose: () -> Unit, onOpenPage: (String) -> Unit, onRead: () -> Unit, onHistory: () -> Unit, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val shape = RoundedCornerShape(Radius.xl)
    Column(
        modifier.fillMaxWidth().clip(shape).background(c.panel).border(1.dp, c.edgeSoft, shape).padding(horizontal = 22.dp).padding(top = 14.dp, bottom = 26.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Column(Modifier.widthIn(max = 620.dp).fillMaxWidth()) {
            Column(Modifier.fillMaxWidth().clickable(onClickLabel = "Einklappen", onClick = onClose).padding(top = 14.dp), Arrangement.spacedBy(Space.s1_5)) {
                Small(topics(a.article))
                Title(a.article.title, 28f, 4)
            }
            MarkdownView(a.article.body, Modifier.padding(top = Space.s3), onOpenPage = onOpenPage)
            Sources(a.article, onOpenPage)
            Row(Modifier.padding(top = Space.s5), Arrangement.spacedBy(Space.s4), Alignment.CenterVertically) {
                TintButton(onRead) { TintLabel("Gelesen") }
                if (a.count > 1) TextLink("Verlauf (${a.count})", onHistory)
            }
        }
    }
}

private fun topics(a: HomeArticleInfo) = "Tagesartikel · " + a.topics.joinToString(" · ")

@Composable
private fun Title(text: String, size: Float, lines: Int) = Text(
    text, color = Impala.colors.text, maxLines = lines, overflow = TextOverflow.Ellipsis,
    style = TextStyle(fontFamily = Literata, fontWeight = FontWeight.SemiBold, fontSize = size.sp, lineHeight = (size * 1.25f).sp),
)

/** „Aus deinen Notizen“ (`.hv-article-src`). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Sources(a: HomeArticleInfo, onOpenPage: (String) -> Unit) {
    if (a.sources.isEmpty()) return
    Text("Aus deinen Notizen", fontSize = TextSize.xs, fontWeight = FontWeight.SemiBold, color = Impala.colors.text2, modifier = Modifier.padding(top = Space.s4, bottom = Space.s2))
    FlowRow(horizontalArrangement = Arrangement.spacedBy(Space.s2), verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        a.sources.forEach { src ->
            TintButton({ onOpenPage(src.id) }, strong = false) { TintLabel(src.title + if (src.archived) " · Archiv" else "", strong = false) }
        }
    }
}

/** Verlauf der Tagesartikel (`openHistory`) als Bottom-Sheet; der neueste ist aufgeklappt. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ArticleHistorySheet(articles: List<HomeArticleInfo>, onOpenPage: (String) -> Unit, onDismiss: () -> Unit) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Text("Tagesartikel", style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(horizontal = Space.s6))
        LazyColumn(contentPadding = PaddingValues(horizontal = Space.s6, vertical = Space.s3)) {
            items(articles, key = { it.id }) { a ->
                var open by rememberSaveable(a.id) { mutableStateOf(a == articles.first()) }
                Column(Modifier.fillMaxWidth().padding(vertical = Space.s3)) {
                    TextButton({ open = !open }, contentPadding = PaddingValues(0.dp)) {
                        Column(Modifier.fillMaxWidth()) {
                            Text(a.day + " · " + a.topics.joinToString(" · "), fontSize = TextSize.xs, fontWeight = FontWeight.SemiBold, color = Impala.colors.text2)
                            Text(a.title, fontWeight = FontWeight.SemiBold, color = Impala.colors.text)
                        }
                    }
                    if (open) {
                        MarkdownView(a.body, Modifier.padding(top = Space.s3), onOpenPage = { onOpenPage(it); onDismiss() })
                        Sources(a) { onOpenPage(it); onDismiss() }
                    }
                }
                HorizontalDivider(color = Impala.colors.edgeSoft)
            }
        }
    }
}
