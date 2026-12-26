package org.impala67.app.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.impala67.app.ImpalaApp
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.GradeInfo
import uniffi.impala_ffi.knownSubjects

/** Lernen (settings-renderer.js `renderLearning`). Beta-Funktionen und Controller gibt es hier noch nicht. */
@Composable
fun LearningSettings(vm: SettingsViewModel, prefs: DevicePrefs) {
    val telemetry by prefs.telemetry.collectAsStateWithLifecycle(true)
    val breakReminder by prefs.breakReminder.collectAsStateWithLifecycle(false)
    val weekGoal by prefs.weekGoalMinutes.collectAsStateWithLifecycle(300)

    val context = LocalContext.current
    val app = remember(context) { context.applicationContext as ImpalaApp }
    val store by produceState<ImpalaStore?>(null, app) {
        value = runCatching { app.store.await() }.getOrNull()
    }
    val currentStore = store
    val grades by produceState<List<GradeInfo>?>(null, currentStore) {
        if (currentStore == null) return@produceState
        currentStore.reads({ it.grades }) { it.grades() }.collect { value = it }
    }
    val activeSubjects by produceState(emptyList<String>(), currentStore) {
        if (currentStore == null) return@produceState
        currentStore.reads({ it.pagesMeta }) { it.topicSuggestions("") }.collect { value = it }
    }
    val allSubjects = remember { knownSubjects() }
    var showGrades by remember { mutableStateOf(false) }

    SettingsGroup("Beim Lernen") {
        SettingsItemSwitch("break-reminder", breakReminder) { vm.setPref { setBreakReminder(it) } }
        // Wie `cycleGoal` in lernzeit.js: Die Schaltfläche springt zur nächsten Stufe.
        SettingsItemRow("week-goal") {
            OutlinedButton(onClick = { vm.setPref { cycleWeekGoal() } }) { Text(formatHours(weekGoal)) }
        }
        SettingsItemSwitch("telemetry", telemetry) { vm.setPref { setTelemetry(it) } }
    }

    // funktion: lernen.schulnoten
    SettingsGroup("Schulnoten") {
        SettingsLinkRow(
            title = "Schulnoten",
            description = grades?.let { GradeFormat.summary(it) } ?: "Noten und gewichteter Schnitt",
            icon = R.drawable.ic_i_graduation,
            onClick = { if (currentStore != null) showGrades = true },
        )
    }

    SubjectsGroup(activeSubjects = activeSubjects, allSubjects = allSubjects)

    if (showGrades && currentStore != null) {
        GradesDialog(store = currentStore, onDismiss = { showGrades = false })
    }
}

// funktion: lernen.faecher
@Composable
private fun SubjectsGroup(activeSubjects: List<String>, allSubjects: List<String>) {
    val c = Impala.colors
    val activeSet = remember(activeSubjects) { activeSubjects.map { it.lowercase() }.toSet() }
    SettingsGroup(
        title = "Fächer",
        footnote = "Notizen und Hefte werden automatisch einem Fach zugeordnet. Über das Seitenmenü lässt sich das Fach jederzeit manuell festlegen.",
    ) {
        if (activeSubjects.isNotEmpty()) {
            SubjectChipSection("Erkannt in deinen Notizen") {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(Space.s1_5),
                    verticalArrangement = Arrangement.spacedBy(Space.s1_5),
                ) {
                    activeSubjects.forEach { subject ->
                        Text(
                            text = subject,
                            color = c.accent,
                            fontSize = TextSize.xs,
                            fontWeight = FontWeight.Medium,
                            modifier = Modifier
                                .clip(CircleShape)
                                .background(c.tint2)
                                .padding(horizontal = 10.dp, vertical = 5.dp),
                        )
                    }
                }
            }
        }
        SubjectChipSection("Alle Fächer (${allSubjects.size})") {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(Space.s1_5),
                verticalArrangement = Arrangement.spacedBy(Space.s1_5),
            ) {
                allSubjects.forEach { subject ->
                    val isActive = subject.lowercase() in activeSet
                    Text(
                        text = subject,
                        color = if (isActive) c.accent else c.text2,
                        fontSize = TextSize.xs,
                        fontWeight = FontWeight.Medium,
                        modifier = Modifier
                            .clip(CircleShape)
                            .background(if (isActive) c.tint2 else c.surfaceHover)
                            .border(1.dp, if (isActive) c.accent else c.edge, CircleShape)
                            .padding(horizontal = 10.dp, vertical = 5.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun SubjectChipSection(title: String, content: @Composable () -> Unit) {
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s3),
        verticalArrangement = Arrangement.spacedBy(Space.s2),
    ) {
        Text(
            text = title,
            color = Impala.colors.text2,
            fontSize = TextSize.xs,
            fontWeight = FontWeight.SemiBold,
        )
        content()
    }
}

/** 120 → „2 h“, 480 → „8 h“. */
internal fun formatHours(minutes: Int): String =
    if (minutes % 60 == 0) "${minutes / 60} h" else "%.1f h".format(minutes / 60.0)
