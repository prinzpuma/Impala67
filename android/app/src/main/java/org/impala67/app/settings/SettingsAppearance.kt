package org.impala67.app.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.impala67.app.ui.theme.DarkStyle
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import org.impala67.app.ui.theme.darkColorsFor

/** Darstellung (settings-renderer.js `renderAppearance`): Design, Layout, Bewegung. */
@Composable
fun AppearanceSettings(vm: SettingsViewModel, prefs: DevicePrefs) {
    val theme by prefs.themeMode.collectAsStateWithLifecycle(ThemeMode.SYSTEM)
    val darkStyle by prefs.darkStyle.collectAsStateWithLifecycle(DarkStyle.GRAPHIT)
    val accent by prefs.accent.collectAsStateWithLifecycle(AccentColor.WALLPAPER)
    val density by prefs.density.collectAsStateWithLifecycle(Density.DEFAULT)
    val fontScale by prefs.fontScale.collectAsStateWithLifecycle(FontScale.NORMAL)
    val tabsInSidebar by prefs.tabsInSidebar.collectAsStateWithLifecycle(false)
    val tabStyle by prefs.tabStyle.collectAsStateWithLifecycle(TabStyle.KOPF)
    val hideBars by prefs.hideSystemBars.collectAsStateWithLifecycle(true)
    val reduceMotion by prefs.reduceMotion.collectAsStateWithLifecycle(false)
    val haptics by prefs.nativeHaptics.collectAsStateWithLifecycle(true)

    SettingsGroup("Design") {
        SettingsItemChoice("theme", listOf(ThemeMode.SYSTEM to "System", ThemeMode.LIGHT to "Hell", ThemeMode.DARK to "Dunkel"), theme) { mode ->
            vm.setPref { setThemeMode(mode) }
        }
        if (Impala.colors.isDark) {
            DarkStyleRow(darkStyle) { style -> vm.setPref { setDarkStyle(style) } }
        }
        AccentRow(accent) { color -> vm.setPref { setAccent(color) } }
    }
    SettingsGroup("Layout") {
        SettingsItemChoice("density", listOf(Density.COMFORTABLE to "Komfortabel", Density.COMPACT to "Kompakt"), density) { d ->
            vm.setPref { setDensity(d) }
        }
        SettingsItemChoice("font-size", listOf(FontScale.SMALL to "Klein", FontScale.NORMAL to "Normal", FontScale.LARGE to "Groß"), fontScale) { f ->
            vm.setPref { setFontScale(f) }
        }
        // Nur im Tablet-Layout gibt es Tabs; auf dem Telefon bleibt die Navigationsleiste.
        SettingsItemChoice("tabs-position", listOf(false to "Oben", true to "Seitenleiste"), tabsInSidebar) { on ->
            vm.setPref { setTabsInSidebar(on) }
        }
        SettingsItemChoice("tab-style", listOf(TabStyle.KOPF to "Kopfzeile", TabStyle.REITER to "Reiter"), tabStyle) { style ->
            vm.setPref { setTabStyle(style) }
        }
        SettingsItemSwitch("fullscreen", hideBars) { on -> vm.setPref { setHideSystemBars(on) } }
    }
    SettingsGroup("Bewegung") {
        SettingsItemSwitch("motion", reduceMotion) { on -> vm.setPref { setReduceMotion(on) } }
        SettingsItemSwitch("haptics", haptics) { on -> vm.setPref { setNativeHaptics(on) } }
    }
}

/** Dunkel-Stil mit 4 neutralen Mini-Vorschaukarten (`.settings-dark-styles` der PWA). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun DarkStyleRow(selected: DarkStyle, onSelect: (DarkStyle) -> Unit) {
    val c = Impala.colors
    Column(
        Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s3),
        verticalArrangement = Arrangement.spacedBy(Space.s2),
    ) {
        SettingsItemHead("dark-style")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(Space.s2), verticalArrangement = Arrangement.spacedBy(Space.s2)) {
            DarkStyle.entries.forEach { style ->
                val pal = darkColorsFor(style)
                val active = style == selected
                Column(
                    Modifier
                        .width(86.dp)
                        .clip(RoundedCornerShape(Radius.md))
                        .border(if (active) 2.dp else 1.dp, if (active) c.accent else c.edgeSoft, RoundedCornerShape(Radius.md))
                        .background(if (active) c.tint else c.surfaceSubtle)
                        .selectable(selected = active, role = Role.RadioButton) { onSelect(style) }
                        .padding(6.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Row(
                        Modifier.fillMaxWidth().height(28.dp).clip(RoundedCornerShape(6.dp)).background(pal.bg0).padding(3.dp),
                        horizontalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        Box(Modifier.width(18.dp).fillMaxHeight().clip(RoundedCornerShape(3.dp)).background(pal.sidebar))
                        Box(Modifier.weight(1f).fillMaxHeight().clip(RoundedCornerShape(3.dp)).background(pal.panel))
                    }
                    Text(style.label, fontSize = TextSize.xs, color = if (active) c.text else c.text2, maxLines = 1)
                }
            }
        }
    }
}

/** Akzentfarbe als Kreise (`.settings-accents` der PWA), mit Titel und Erläuterung wie `UI.row`. */
@Composable
private fun AccentRow(selected: AccentColor, onSelect: (AccentColor) -> Unit) {
    Column(
        Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s3),
        verticalArrangement = Arrangement.spacedBy(Space.s2),
    ) {
        SettingsItemHead("accent")
        Row(horizontalArrangement = Arrangement.spacedBy(Space.s3)) {
            val dark = Impala.colors.isDark
            AccentColor.entries.filter { it != AccentColor.WALLPAPER || wallpaperAccentAvailable }.forEach { color ->
                AccentSwatch(color.resolve(dark), color == selected, ACCENT_LABELS.getValue(color)) { onSelect(color) }
            }
        }
    }
}

private val ACCENT_LABELS = mapOf(
    AccentColor.WALLPAPER to "Hintergrundbild", AccentColor.BLUE to "Blau", AccentColor.VIOLET to "Violett", AccentColor.GREEN to "Grün", AccentColor.ORANGE to "Orange",
)
