package org.impala67.app.settings

import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.impala67.app.ImpalaApp
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import uniffi.impala_ffi.GradeInfo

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

    if (showGrades && currentStore != null) {
        GradesDialog(store = currentStore, onDismiss = { showGrades = false })
    }
}

/** 120 → „2 h“, 480 → „8 h“. */
internal fun formatHours(minutes: Int): String =
    if (minutes % 60 == 0) "${minutes / 60} h" else "%.1f h".format(minutes / 60.0)
