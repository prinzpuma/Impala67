package org.impala67.app.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize

/** Suchfeld über der Bereichsliste mit höchstens acht Treffern; ein Treffer öffnet seinen Bereich. */
@Composable
fun SettingsSearchBox(onOpen: (String) -> Unit) {
    val c = Impala.colors
    var query by rememberSaveable { mutableStateOf("") }
    val hits = remember(query) { SettingsCatalog.search(query) }
    Column(Modifier.fillMaxWidth().padding(bottom = Space.s4)) {
        OutlinedTextField(
            query, { query = it }, Modifier.fillMaxWidth(), singleLine = true,
            placeholder = { Text("Suchen") },
            leadingIcon = { Icon(painterResource(R.drawable.ic_i_search), null, Modifier.size(18.dp)) },
        )
        if (query.isNotBlank() && hits.isEmpty()) {
            Text("Keine Einstellung gefunden", Modifier.padding(Space.s3), color = c.text2, fontSize = TextSize.sm)
        }
        hits.forEach { item ->
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.md)).clickable { onOpen(item.section) }.padding(horizontal = Space.s3, vertical = Space.s2),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(item.label, color = c.text, fontSize = TextSize.base, fontWeight = FontWeight.SemiBold)
                    Text(listOf(SettingsCatalog.section(item.section).label, item.description).filter { it.isNotEmpty() }.joinToString(" · "), color = c.text2, fontSize = TextSize.xs)
                }
                Icon(painterResource(R.drawable.ic_i_chevron_right), null, Modifier.size(16.dp), tint = c.text2)
            }
        }
    }
}
