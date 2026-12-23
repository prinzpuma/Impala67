package org.impala67.app.settings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle

/** Allgemein (settings-renderer.js `renderGeneral`): Start, Startseite und Notizen. */
@Composable
fun GeneralSettings(vm: SettingsViewModel, prefs: DevicePrefs) {
    val values by vm.values.collectAsStateWithLifecycle()
    val startLibrary by prefs.startLibrary.collectAsStateWithLifecycle(false)
    val s = values

    SettingsGroup("Beim Start") {
        SettingsItemSwitch("start-library", startLibrary) { on -> vm.setPref { setStartLibrary(on) } }
    }
    // TODO(desk): Vorschläge „+ Fach“ unter den Themen fehlen, bis die Fächer-Auswertung nativ ist.
    SettingsGroup("Startseite") {
        SettingsItemField("home-name", s?.userName ?: "", "Optional") { vm.saveUserName(it) }
        SettingsItemSwitch("home-article", s?.homeArticle ?: true) { vm.setHomeArticle(it) }
        SettingsItemField("home-topics", s?.homeTopics ?: "", "Automatisch") { vm.saveHomeTopics(it) }
    }
    SettingsGroup("Notizen") {
        SettingsItemSwitch("related-pages", s?.relatedPages ?: true) { vm.setRelatedPages(it) }
    }
}
