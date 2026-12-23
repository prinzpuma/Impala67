package org.impala67.app.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.annotation.DrawableRes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalContext
import android.os.Build
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.ui.components.PanelCard
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space

/** Gruppe wie `UI.group` der PWA: Überschrift über einer Karte, optional mit Fußnote. */
@Composable
fun SettingsGroup(title: String, footnote: String? = null, content: @Composable () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(bottom = Space.s6), verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        Text(title, style = MaterialTheme.typography.titleSmall, color = Impala.colors.text2, modifier = Modifier.padding(horizontal = Space.s1))
        PanelCard(Modifier.fillMaxWidth()) { content() }
        footnote?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = Impala.colors.text2, modifier = Modifier.padding(horizontal = Space.s1)) }
    }
}

/** Zugeklappte Karte (`UI.disclosure` der PWA) für seltene oder heikle Einstellungen. */
@Composable
fun SettingsDisclosure(title: String, description: String, content: @Composable () -> Unit) {
    var open by rememberSaveable(title) { mutableStateOf(false) }
    PanelCard(Modifier.fillMaxWidth().padding(bottom = Space.s4)) {
        ListItem(
            modifier = Modifier.clickable(role = Role.Button, onClickLabel = if (open) "Zuklappen" else "Aufklappen") { open = !open },
            supportingContent = { Text(description) },
            trailingContent = {
                Icon(painterResource(if (open) R.drawable.ic_i_chevron_down else R.drawable.ic_i_chevron_right), contentDescription = null, tint = Impala.colors.text2)
            },
            colors = ListItemDefaults.colors(containerColor = Color.Transparent),
        ) { Text(title) }
        if (open) content()
    }
}

/** Weißes Symbol auf der farbigen Fläche eines Bereichs. */
@Composable
fun SettingsTile(@DrawableRes icon: Int, color: Color) {
    Box(Modifier.size(28.dp).clip(RoundedCornerShape(9.dp)).background(color), contentAlignment = Alignment.Center) {
        Icon(painterResource(icon), contentDescription = null, Modifier.size(16.dp), tint = Color.White)
    }
}

/** Zeile mit Schalter (`switchControl` der PWA). */
@Composable
fun SettingsSwitchRow(title: String, description: String?, checked: Boolean, onChange: (Boolean) -> Unit) {
    ListItem(
        supportingContent = if (description != null) { { Text(description) } } else null,
        trailingContent = { Switch(checked = checked, onCheckedChange = onChange) },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
    ) { Text(title) }
}

/** Zeile mit frei wählbarem Inhalt rechts (Auswahl, Schaltfläche, Wert). */
@Composable
fun SettingsRow(title: String, description: String?, trailing: (@Composable () -> Unit)? = null) {
    ListItem(
        supportingContent = if (description != null) { { Text(description) } } else null,
        trailingContent = trailing,
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
    ) { Text(title) }
}

/** Zeile einer Einstellung aus dem Katalog; [description] nur für Texte, die den aktuellen Zustand nennen. */
@Composable
fun SettingsItemRow(id: String, description: String? = null, trailing: (@Composable () -> Unit)? = null) {
    val item = SettingsCatalog.item(id)
    SettingsRow(item.label, description ?: item.description.ifEmpty { null }, trailing)
}

/** Schalter einer Einstellung aus dem Katalog. */
@Composable
fun SettingsItemSwitch(id: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    val item = SettingsCatalog.item(id)
    SettingsSwitchRow(item.label, item.description.ifEmpty { null }, checked, onChange)
}

/** Auswahl einer Einstellung aus dem Katalog. */
@Composable
fun <T> SettingsItemChoice(id: String, options: List<Pair<T, String>>, selected: T, onSelect: (T) -> Unit) {
    val item = SettingsCatalog.item(id)
    SettingsChoiceRow(title = item.label, description = item.description.ifEmpty { null }, options = options, selected = selected, onSelect = onSelect)
}

/** Titel und Erklärung einer Einstellung über einem eigenen Bedienelement (Farben, Vorschaukarten). */
@Composable
fun SettingsItemHead(id: String) {
    val item = SettingsCatalog.item(id)
    Text(item.label, style = MaterialTheme.typography.titleMedium)
    if (item.description.isNotEmpty()) Text(item.description, style = MaterialTheme.typography.bodySmall, color = Impala.colors.text2)
}

/** Zeile zum Öffnen eines Bereichs (Übersichtsliste, „Verwalten“). */
@Composable
fun SettingsLinkRow(title: String, description: String?, icon: Int? = null, tile: Color = Color.Unspecified, onClick: () -> Unit) {
    ListItem(
        modifier = Modifier.clickable(role = Role.Button, onClick = onClick),
        supportingContent = if (description != null) { { Text(description) } } else null,
        leadingContent = if (icon != null) {
            { if (tile == Color.Unspecified) Icon(painterResource(icon), contentDescription = null, tint = Impala.colors.text2) else SettingsTile(icon, tile) }
        } else null,
        trailingContent = { Icon(painterResource(R.drawable.ic_i_chevron_right), contentDescription = null, tint = Impala.colors.text2) },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
    ) { Text(title) }
}

/** Kreis-Auswahlpunkt für Akzentfarben (`.settings-accents` der PWA). */
@Composable
fun AccentSwatch(color: Color, selected: Boolean, label: String, onSelect: () -> Unit) {
    val ring = if (selected) Modifier.border(2.dp, MaterialTheme.colorScheme.onSurface, CircleShape) else Modifier
    Box(
        Modifier
            .size(44.dp)
            .padding(4.dp)
            .clip(CircleShape)
            .background(color)
            .then(ring)
            .selectable(selected = selected, role = Role.RadioButton, onClick = onSelect)
            .semantics { contentDescription = label },
    )
}

/** Farbe aus dem Android-Hintergrundbild gibt es erst ab Android 12 (Material You). */
val wallpaperAccentAvailable get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S

/**
 * Tatsächliche Akzentfarbe; [AccentColor.WALLPAPER] fällt vor Android 12 auf Blau zurück. Im Dunkeln liegt
 * die Hintergrundbild-Farbe zwischen hellem und dunklem Material-You-Ton – gedämpft wie die PWA-Akzente
 * (#6B8CAE), statt des grellen Pastells aus dem dunklen Schema.
 */
@Composable
fun AccentColor.resolve(dark: Boolean): Color {
    if (this == AccentColor.WALLPAPER && wallpaperAccentAvailable) {
        val context = LocalContext.current
        val light = dynamicLightColorScheme(context).primary
        return if (dark) lerp(dynamicDarkColorScheme(context).primary, light, 0.45f) else light
    }
    return Color(if (dark) this.dark else light)
}
