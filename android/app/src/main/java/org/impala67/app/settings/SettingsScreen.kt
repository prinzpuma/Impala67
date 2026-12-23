package org.impala67.app.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.lifecycle.viewmodel.compose.viewModel
import org.impala67.app.core.ImpalaStore
import org.impala67.app.ui.components.PanelCard
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space

/**
 * Abschnittsliste der Einstellungen ([SettingsCatalog]). Die Shell entscheidet, ob sie
 * allein steht (Telefon) oder neben [SettingsSection] (Tablet, Liste + Detail).
 */
@Composable
fun SettingsSections(onOpen: (String) -> Unit, modifier: Modifier = Modifier) {
    Column(
        modifier.fillMaxSize().background(Impala.colors.panel)
            .verticalScroll(rememberScrollState()).padding(horizontal = Space.s4, vertical = Space.s2),
    ) {
        SettingsSearchBox(onOpen)
        PanelCard(Modifier.fillMaxWidth()) {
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
) {
    val vm: SettingsViewModel = viewModel { SettingsViewModel(store, prefs) }
    LaunchedEffect(vm) { vm.messages.collect { toast(it) } }
    val info = SettingsCatalog.section(section)
    Column(
        modifier.fillMaxSize().background(Impala.colors.panel)
            .verticalScroll(rememberScrollState())
            .padding(contentPadding),
    ) {
        // `.settings-page-head h2`: Rundschrift, 32 px, halbfett.
        Text(
            info.label, style = MaterialTheme.typography.headlineLarge.copy(fontWeight = FontWeight.SemiBold), color = Impala.colors.text,
            modifier = Modifier.padding(bottom = Space.s5),
        )
        when (info.id) {
            "appearance" -> AppearanceSettings(vm, prefs)
            "ai" -> AiSettings(vm)
            "learning" -> LearningSettings(vm, prefs)
            "sync" -> SyncSettings(vm, prefs, toast)
            "app" -> AppSettings(vm, prefs)
            else -> GeneralSettings(vm, prefs)
        }
    }
}
