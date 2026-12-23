package org.impala67.app.settings

import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle

/** Lernen (settings-renderer.js `renderLearning`). Beta-Funktionen und Controller gibt es hier noch nicht. */
@Composable
fun LearningSettings(vm: SettingsViewModel, prefs: DevicePrefs) {
    val overlearn by prefs.overlearn.collectAsStateWithLifecycle(false)
    val confidence by prefs.confidence.collectAsStateWithLifecycle(false)
    val telemetry by prefs.telemetry.collectAsStateWithLifecycle(true)
    val breakReminder by prefs.breakReminder.collectAsStateWithLifecycle(false)
    val weekGoal by prefs.weekGoalMinutes.collectAsStateWithLifecycle(300)

    SettingsGroup("Lernverhalten") {
        SettingsItemSwitch("overlearn", overlearn) { vm.setPref { setOverlearn(it) } }
        SettingsItemSwitch("confidence", confidence) { vm.setPref { setConfidence(it) } }
        SettingsItemSwitch("telemetry", telemetry) { vm.setPref { setTelemetry(it) } }
        SettingsItemSwitch("break-reminder", breakReminder) { vm.setPref { setBreakReminder(it) } }
        // Wie `cycleGoal` in lernzeit.js: Die Schaltfläche springt zur nächsten Stufe.
        SettingsItemRow("week-goal") {
            OutlinedButton(onClick = { vm.setPref { cycleWeekGoal() } }) { Text(formatHours(weekGoal)) }
        }
    }
}

/** 120 → „2 h“, 480 → „8 h“. */
internal fun formatHours(minutes: Int): String =
    if (minutes % 60 == 0) "${minutes / 60} h" else "%.1f h".format(minutes / 60.0)
