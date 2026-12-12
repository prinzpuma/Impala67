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
import androidx.compose.material3.MaterialTheme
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

/** Darstellung (settings-renderer.js `renderAppearance`): Design, Lesbarkeit, Oberfläche. */
@Composable
fun AppearanceSettings(vm: SettingsViewModel, prefs: DevicePrefs) {
    val values by vm.values.collectAsStateWithLifecycle()
    val theme by prefs.themeMode.collectAsStateWithLifecycle(ThemeMode.SYSTEM)
    val darkStyle by prefs.darkStyle.collectAsStateWithLifecycle(DarkStyle.GRAPHIT)
    val accent by prefs.accent.collectAsStateWithLifecycle(AccentColor.WALLPAPER)
    val density by prefs.density.collectAsStateWithLifecycle(Density.DEFAULT)
    val fontScale by prefs.fontScale.collectAsStateWithLifecycle(FontScale.NORMAL)
    val reduceMotion by prefs.reduceMotion.collectAsStateWithLifecycle(false)
    val haptics by prefs.nativeHaptics.collectAsStateWithLifecycle(true)
    val hideBars by prefs.hideSystemBars.collectAsStateWithLifecycle(true)
    val tabsInSidebar by prefs.tabsInSidebar.collectAsStateWithLifecycle(false)
    val tabStyle by prefs.tabStyle.collectAsStateWithLifecycle(TabStyle.KOPF)
    val startLibrary by prefs.startLibrary.collectAsStateWithLifecycle(false)
    val s = values

    SettingsGroup("Design") {
        SettingsChoiceRow(
            title = "Erscheinungsbild",
            description = if (theme == ThemeMode.SYSTEM) "Folgt automatisch deinem Gerät" else "Manuell festgelegt",
            options = listOf(ThemeMode.SYSTEM to "System", ThemeMode.LIGHT to "Hell", ThemeMode.DARK to "Dunkel"),
            selected = theme,
            onSelect = { mode -> vm.setPref { setThemeMode(mode) } },
        )
        if (Impala.colors.isDark) {
            DarkStyleRow(darkStyle) { style -> vm.setPref { setDarkStyle(style) } }
        }
        AccentRow(accent) { color -> vm.setPref { setAccent(color) } }
        SettingsChoiceRow(
            title = "Darstellungsdichte",
            description = "Bestimmt Abstände und Informationsdichte",
            options = listOf(Density.COMPACT to "Kompakt", Density.COMFORTABLE to "Komfortabel"),
            selected = density,
            onSelect = { d -> vm.setPref { setDensity(d) } },
        )
        SettingsSwitchRow(
            "Vollbild", "Status- und Navigationsleiste ausblenden – Wischen vom Rand zeigt sie kurz an", hideBars,
        ) { on -> vm.setPref { setHideSystemBars(on) } }
    }
    SettingsGroup("Lesbarkeit") {
        SettingsChoiceRow(
            title = "Schriftgröße",
            description = "Gilt appweit",
            options = listOf(FontScale.SMALL to "Klein", FontScale.NORMAL to "Normal", FontScale.LARGE to "Groß"),
            selected = fontScale,
            onSelect = { f -> vm.setPref { setFontScale(f) } },
        )
        SettingsSwitchRow(
            "Performance-Modus", "Für ältere Geräte: ohne Animationen, Milchglas-Effekte und Handschrift-Erkennung", reduceMotion,
        ) { on -> vm.setPref { setReduceMotion(on) } }
        SettingsSwitchRow(
            "Haptisches Feedback", "Taktile Vibrationen bei Aktionen, Werkzeugwechsel und Bewertungen", haptics,
        ) { on -> vm.setPref { setNativeHaptics(on) } }
    }
    // TODO(desk): Vorschläge „+ Fach“ unter den Themen (aus den aktiven Notizen) fehlen, bis die Fächer-Auswertung nativ ist.
    SettingsGroup("Oberfläche") {
        // Nur im Tablet-Layout gibt es Tabs; auf dem Telefon bleibt die Navigationsleiste.
        SettingsChoiceRow(
            title = "Tab-Anordnung",
            description = if (tabsInSidebar) "Vertikale Tabs in der Seitenleiste, offene Seiten im Baum markiert" else "Horizontale Leiste über dem Inhalt",
            options = listOf(false to "Oben", true to "Seitenleiste"),
            selected = tabsInSidebar,
            onSelect = { on -> vm.setPref { setTabsInSidebar(on) } },
        )
        SettingsChoiceRow(
            title = "Tab-Stil",
            description = if (tabStyle == TabStyle.REITER) "Reiter, die am Inhalt hängen (Komfortabel, Tabs oben)" else "Erste Zeile im Inhaltsbereich",
            options = listOf(TabStyle.KOPF to "Kopfzeile", TabStyle.REITER to "Reiter"),
            selected = tabStyle,
            onSelect = { style -> vm.setPref { setTabStyle(style) } },
        )
        SettingsSwitchRow(
            "In der Heft-Bibliothek starten",
            "Öffnet beim Start das Regal statt der zuletzt offenen Seite – nur auf diesem Gerät",
            startLibrary,
        ) { on -> vm.setPref { setStartLibrary(on) } }
        SettingsTextField(
            label = "Begrüßungsname",
            stored = s?.userName ?: "",
            placeholder = "Optional",
            supporting = "Erscheint in der Begrüßung auf der Startseite. Auch der Betreiber des Sync-Servers sieht ihn.",
            onCommit = { vm.saveUserName(it) },
        )
        SettingsSwitchRow(
            "Tagesartikel", "Die KI fasst deine Notizen einmal am Tag als kurzen Artikel auf der Startseite zusammen",
            s?.homeArticle ?: true,
        ) { vm.setHomeArticle(it) }
        SettingsSwitchRow(
            "Verwandte Seiten", "Bis zu drei inhaltlich ähnliche Seiten unter jeder Notiz (braucht die lokale KI)",
            s?.relatedPages ?: true,
        ) { vm.setRelatedPages(it) }
        SettingsTextField(
            label = "Themen für den Tagesartikel",
            stored = s?.homeTopics ?: "",
            placeholder = "Automatisch",
            supporting = "Kommagetrennt, wechseln täglich. Leer = jeden Tag eines deiner aktiven Fächer",
            onCommit = { vm.saveHomeTopics(it) },
        )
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
        Text("Dunkel-Stil", style = MaterialTheme.typography.titleMedium)
        Text("Farbpalette für den dunklen Modus", style = MaterialTheme.typography.bodySmall, color = c.text2)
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
        Text("Akzentfarbe", style = MaterialTheme.typography.titleMedium)
        Text(
            "Für Auswahl, Fokus und wichtige Aktionen",
            style = MaterialTheme.typography.bodySmall,
            color = Impala.colors.text2,
        )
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
