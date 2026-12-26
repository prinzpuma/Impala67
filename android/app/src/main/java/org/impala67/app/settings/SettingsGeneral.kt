package org.impala67.app.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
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
            HomeTopicsRow(
                stored = s?.homeTopics.orEmpty(),
                suggestions = suggestions.orEmpty(),
                onCommit = { vm.saveHomeTopics(it) },
            )
        }
    }
    SettingsGroup("Notizen") {
        SettingsItemSwitch("related-pages", s?.relatedPages ?: true) { vm.setRelatedPages(it) }
    }
}

/** Themen-Eingabe samt Vorschlags-Chips; filtert auch noch ungespeicherte Einträge sofort heraus. */
// funktion: lernen.faecher
@Composable
private fun HomeTopicsRow(
    stored: String,
    suggestions: List<String>,
    onCommit: (String) -> Unit,
) {
    var draft by remember(stored) { mutableStateOf(stored) }
    var sent by remember(stored) { mutableStateOf(stored) }
    var wasFocused by remember { mutableStateOf(false) }
    val currentCommit by rememberUpdatedState(onCommit)
    val label = SettingsCatalog.item("home-topics").label

    fun commit() {
        if (draft.trim() == sent.trim()) return
        sent = draft
        currentCommit(draft)
    }

    val leave by rememberUpdatedState(::commit)
    DisposableEffect(Unit) { onDispose { leave() } }

    val visibleSuggestions = remember(suggestions, draft) {
        filterTopicSuggestions(suggestions, draft)
    }

    Column(
        Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s3),
        verticalArrangement = Arrangement.spacedBy(Space.s2),
    ) {
        SettingsItemHead("home-topics")
        SettingsInput(
            value = draft,
            onChange = { draft = it },
            placeholder = "Automatisch",
            modifier = Modifier
                .fillMaxWidth()
                .semantics { contentDescription = label }
                .onFocusChanged { state ->
                    if (wasFocused && !state.isFocused) commit()
                    wasFocused = state.isFocused
                },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { commit() }),
        )
        TopicChips(visibleSuggestions) { subject ->
            val updated = appendTopic(draft, subject)
            draft = updated
            sent = updated
            currentCommit(updated)
        }
    }
}

/** „+ Mathematik“ … (`#homeTopicChips`): Antippen ergänzt das Thema. */
// funktion: lernen.faecher
@Composable
private fun TopicChips(subjects: List<String>, onAdd: (String) -> Unit) {
    if (subjects.isEmpty()) return
    val c = Impala.colors
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(Space.s1_5),
        verticalArrangement = Arrangement.spacedBy(Space.s1_5),
    ) {
        subjects.forEach { name ->
            Row(
                Modifier
                    .heightIn(min = 32.dp)
                    .clip(CircleShape)
                    .background(c.tint2)
                    .border(1.dp, c.accentBorder, CircleShape)
                    .clickable { onAdd(name) }
                    .padding(horizontal = Space.s3),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.s1),
            ) {
                Icon(painterResource(R.drawable.ic_i_plus), null, Modifier.size(13.dp), tint = c.accent)
                Text(name, color = c.accent, fontSize = TextSize.xs, fontWeight = FontWeight.Medium)
            }
        }
    }
}

private fun splitTopics(raw: String): List<String> =
    raw.split(',', ';', '\n').map { it.trim() }.filter { it.isNotEmpty() }

private fun filterTopicSuggestions(suggestions: List<String>, rawTopics: String): List<String> {
    val present = splitTopics(rawTopics).map { it.lowercase() }.toSet()
    return suggestions.filter { it.lowercase() !in present }
}

private fun appendTopic(rawTopics: String, subject: String): String {
    val existing = splitTopics(rawTopics)
    val updated = if (existing.any { it.equals(subject, ignoreCase = true) }) existing else existing + subject
    return updated.joinToString(", ")
}
