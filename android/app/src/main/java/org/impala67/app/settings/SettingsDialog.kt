package org.impala67.app.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.ui.desk.appSafeInsets
import org.impala67.app.ui.desk.isNarrowWindow
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.SettingsSectionDef

/**
 * Einstellungen als Fenster wie `.settings-modal-v2` der PWA: höchstens 980 × 720 dp, links die Bereiche
 * (`.settings-sidebar`, 252 dp), rechts die gewählte Seite, oben rechts ×. Im schmalen Fenster füllt es den
 * Bildschirm und zeigt erst die Bereiche ([section] leer), dann die gewählte Seite.
 */
// funktion: einstellungen.speichern-leiste
@Composable
fun SettingsDialog(
    section: String,
    store: ImpalaStore,
    prefs: DevicePrefs,
    onSection: (String) -> Unit,
    onDismiss: () -> Unit,
    toast: (String) -> Unit,
) {
    val c = Impala.colors
    val narrow = isNarrowWindow()
    val vm: SettingsViewModel = viewModel { SettingsViewModel(store, prefs) }
    val hasUnsavedChanges by vm.hasUnsavedChanges.collectAsStateWithLifecycle()
    var showDiscardConfirm by remember { mutableStateOf(false) }

    LaunchedEffect(vm) { vm.messages.collect { toast(it) } }

    val requestClose: () -> Unit = {
        if (hasUnsavedChanges) showDiscardConfirm = true else onDismiss()
    }
    val back: () -> Unit = {
        if (narrow && section.isNotEmpty()) onSection("") else requestClose()
    }

    // Bis unter das Kamera-Loch malen, sonst bliebe daneben ein dunkler Streifen (`decorFitsSystemWindows`).
    // Dialoge erben keine Inhaltsfarbe: Texte ohne eigene Farbe wären sonst schwarz.
    Dialog(back, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) { CompositionLocalProvider(LocalContentColor provides c.text) {
        if (narrow) {
            Column(Modifier.fillMaxSize().background(c.panel).windowInsetsPadding(appSafeInsets())) {
                Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (section.isNotEmpty()) RoundButton(R.drawable.ic_i_chevron_left, "Zurück", onClick = back)
                    Text("Einstellungen", Modifier.weight(1f).padding(horizontal = 8.dp), fontSize = TextSize.md, fontWeight = FontWeight.Bold, color = c.text)
                    RoundButton(R.drawable.ic_i_x, "Schließen", onClick = requestClose)
                }
                if (section.isEmpty()) SettingsSections(onSection, Modifier.weight(1f))
                else SettingsSection(
                    SettingsCatalog.section(section).id, store, prefs, toast, Modifier.weight(1f),
                    onOpenSection = onSection,
                    vm = vm,
                    collectMessages = false,
                )
                if (hasUnsavedChanges) {
                    SettingsSaveBar(
                        onDiscard = vm::discardAllDrafts,
                        onSave = vm::saveAllDrafts,
                    )
                }
            }
        } else {
            val active = SettingsCatalog.section(section)
            // Telefon quer: wenig Höhe, also kleinerer Rand.
            val short = LocalConfiguration.current.screenHeightDp < 480
            Box(
                Modifier.windowInsetsPadding(appSafeInsets()).padding(if (short) 8.dp else 24.dp).widthIn(max = 980.dp).heightIn(max = 720.dp).fillMaxSize()
                    .clip(RoundedCornerShape(Radius.xl)).background(c.panel),
            ) {
                Row(Modifier.fillMaxSize()) {
                    Column(
                        Modifier.width(252.dp).fillMaxHeight().background(c.surfaceSubtle).verticalScroll(rememberScrollState())
                            .padding(horizontal = 12.dp, vertical = 20.dp),
                        verticalArrangement = Arrangement.spacedBy(3.dp),
                    ) {
                        Text(
                            "Einstellungen", Modifier.padding(start = 10.dp, end = 10.dp, bottom = 14.dp),
                            fontSize = TextSize.md, fontWeight = FontWeight.Bold, color = c.text,
                        )
                        SettingsSearchBox(onSection)
                        SettingsCatalog.sections.forEach { info ->
                            NavItem(info, info == active) { onSection(info.id) }
                        }
                    }
                    Column(Modifier.weight(1f).fillMaxHeight()) {
                        SettingsSection(
                            active.id, store, prefs, toast, Modifier.weight(1f),
                            contentPadding = PaddingValues(start = 48.dp, end = 48.dp, top = 38.dp, bottom = 48.dp),
                            onOpenSection = onSection,
                            vm = vm,
                            collectMessages = false,
                        )
                        if (hasUnsavedChanges) {
                            SettingsSaveBar(
                                onDiscard = vm::discardAllDrafts,
                                onSave = vm::saveAllDrafts,
                            )
                        }
                    }
                }
                RoundButton(R.drawable.ic_i_x, "Schließen", Modifier.align(Alignment.TopEnd).padding(top = 12.dp, end = 14.dp), requestClose)
            }
        }
        if (showDiscardConfirm) {
            AlertDialog(
                onDismissRequest = { showDiscardConfirm = false },
                title = { Text("Änderungen verwerfen?") },
                text = { Text("Du hast ungespeicherte Änderungen in den Einstellungen.") },
                confirmButton = {
                    TextButton(
                        onClick = {
                            showDiscardConfirm = false
                            vm.discardAllDrafts()
                            onDismiss()
                        },
                        colors = ButtonDefaults.textButtonColors(contentColor = c.danger),
                    ) { Text("Verwerfen") }
                },
                dismissButton = {
                    TextButton(onClick = { showDiscardConfirm = false }) { Text("Abbrechen") }
                },
            )
        }
    } }
}

// funktion: einstellungen.speichern-leiste
@Composable
private fun SettingsSaveBar(
    onDiscard: () -> Unit,
    onSave: () -> Unit,
) {
    val c = Impala.colors
    Column(Modifier.fillMaxWidth().background(c.panel)) {
        HorizontalDivider(color = c.edgeSoft)
        BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s3)) {
            val label: @Composable (Modifier) -> Unit = { m ->
                Text(
                    "Ungespeicherte Änderungen",
                    modifier = m,
                    fontSize = TextSize.sm,
                    fontWeight = FontWeight.Medium,
                    color = c.text2,
                )
            }
            val actions: @Composable (Modifier) -> Unit = { m ->
                Row(
                    modifier = m,
                    horizontalArrangement = Arrangement.spacedBy(Space.s2, Alignment.End),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    OutlinedButton(onClick = onDiscard) { Text("Verwerfen") }
                    Button(onClick = onSave) { Text("Speichern") }
                }
            }
            if (maxWidth < 460.dp) {
                Column(verticalArrangement = Arrangement.spacedBy(Space.s2)) {
                    label(Modifier)
                    actions(Modifier.fillMaxWidth())
                }
            } else {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Space.s3),
                ) {
                    label(Modifier.weight(1f))
                    actions(Modifier)
                }
            }
        }
    }
}

@Composable
private fun RoundButton(icon: Int, label: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Box(
        modifier.size(32.dp).clip(RoundedCornerShape(50)).clickable(onClickLabel = label, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { Icon(painterResource(icon), label, Modifier.size(16.dp), tint = Impala.colors.text2) }
}

/** `.settings-nav-item`: 40 dp hoch, aktiv mit Akzent-Tönung, Symbol auf farbiger Fläche. */
@Composable
private fun NavItem(info: SettingsSectionDef, active: Boolean, onClick: () -> Unit) {
    val c = Impala.colors
    Row(
        Modifier.fillMaxWidth().heightIn(min = 40.dp).clip(RoundedCornerShape(Radius.md))
            .background(if (active) c.tint2 else Color.Transparent)
            .clickable(role = Role.Tab, onClick = onClick).padding(horizontal = 9.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        SettingsTile(info.iconRes, info.tile)
        Text(info.label, fontSize = TextSize.base, fontWeight = FontWeight.SemiBold, color = if (active) c.text else c.text2)
    }
}
