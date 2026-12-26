package org.impala67.app.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.lifecycle.viewmodel.compose.viewModel
import org.impala67.app.core.ImpalaStore
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space

/**
 * Abschnittsliste der Einstellungen ([SettingsCatalog]), im schmalen Fenster die Übersicht vor [SettingsSection].
 */
@Composable
fun SettingsSections(onOpen: (String) -> Unit, modifier: Modifier = Modifier) {
    Column(
        modifier.fillMaxSize().background(Impala.colors.panel)
            .verticalScroll(rememberScrollState()).padding(horizontal = Space.s4, vertical = Space.s2),
    ) {
        SettingsSearchBox(onOpen)
        SettingsCard {
            SettingsCatalog.sections.forEach { section ->
                SettingsLinkRow(section.label, section.description, section.iconRes, section.tile) { onOpen(section.id) }
            }
        }
    }
}

/**
 * Detailseite eines Abschnitts (`renderSettingsPage` der PWA). [section] ist die ID aus [SettingsSections];
 * unbekannte IDs zeigen „Allgemein“. Meldungen wie „Name gespeichert.“ gehen an [toast].
 */
@Composable
fun SettingsSection(
    section: String,
    store: ImpalaStore,
    prefs: DevicePrefs,
    toast: (String) -> Unit = {},
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(start = Space.s4, end = Space.s4, top = Space.s4, bottom = Space.s8),
    onOpenSection: (String) -> Unit = {},
    vm: SettingsViewModel? = null,
    collectMessages: Boolean = true,
) {
    val activeVm = vm ?: viewModel { SettingsViewModel(store, prefs) }
    if (collectMessages) {
        LaunchedEffect(activeVm) { activeVm.messages.collect { toast(it) } }
    }
    val info = SettingsCatalog.section(section)
    Column(
        modifier.fillMaxSize().background(Impala.colors.panel)
            .verticalScroll(rememberScrollState())
            .padding(contentPadding),
    ) {
        // `.settings-page-head h2`: Oberflächenschrift (`--font-display`), 28 px, halbfett.
        Text(
            info.label, fontSize = 28.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.01).em, color = Impala.colors.text,
            modifier = Modifier.padding(bottom = Space.s5),
        )
        when (info.id) {
            "appearance" -> AppearanceSettings(activeVm, prefs)
            "ai" -> AiSettings(activeVm, onOpenSection = onOpenSection)
            "learning" -> LearningSettings(activeVm, prefs)
            "sync" -> SyncSettings(activeVm, prefs, toast)
            "app" -> AppSettings(activeVm, prefs)
            else -> GeneralSettings(activeVm, prefs)
        }
    }
}
