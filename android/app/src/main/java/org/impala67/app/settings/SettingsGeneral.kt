package org.impala67.app.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize

/** Allgemein (settings-renderer.js `renderGeneral`): Start und Notizen. */
@Composable
fun GeneralSettings(vm: SettingsViewModel, prefs: DevicePrefs) {
    val values by vm.values.collectAsStateWithLifecycle()
    val startLibrary by prefs.startLibrary.collectAsStateWithLifecycle(false)
    val suggestions by vm.topicSuggestions.collectAsStateWithLifecycle()
    val s = values

    SettingsGroup("Start") {
        SettingsItemSwitch("start-library", startLibrary) { on -> vm.setPref { setStartLibrary(on) } }
        SettingsItemField("home-name", s?.userName ?: "", "Optional") { vm.saveUserName(it) }
        SettingsItemSwitch("home-article", s?.homeArticle ?: true) { vm.setHomeArticle(it) }
        if (s?.homeArticle != false) {
            val topics = s?.homeTopics.orEmpty()
            SettingsItemField("home-topics", topics, "Automatisch") { vm.saveHomeTopics(it) }
            TopicChips(suggestions.orEmpty()) { vm.saveHomeTopics(listOf(topics.trim(), it).filter(String::isNotEmpty).joinToString(", ")) }
        }
    }
    SettingsGroup("Notizen") {
        SettingsItemSwitch("related-pages", s?.relatedPages ?: true) { vm.setRelatedPages(it) }
    }
}

/** „+ Mathematik“ … (`#homeTopicChips`): Antippen ergänzt das Thema. */
@Composable
private fun TopicChips(subjects: List<String>, onAdd: (String) -> Unit) {
    if (subjects.isEmpty()) return
    val c = Impala.colors
    FlowRow(
        Modifier.padding(start = Space.s4, end = Space.s4, bottom = Space.s3),
        horizontalArrangement = Arrangement.spacedBy(Space.s1_5), verticalArrangement = Arrangement.spacedBy(Space.s1_5),
    ) {
        subjects.forEach { name ->
            Row(
                Modifier.heightIn(min = 32.dp).clip(CircleShape).background(c.surface).clickable { onAdd(name) }.padding(horizontal = Space.s3),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s1),
            ) {
                Icon(painterResource(R.drawable.ic_i_plus), null, Modifier.size(13.dp), tint = c.text2)
                Text(name, color = c.text, fontSize = TextSize.sm)
            }
        }
    }
}
