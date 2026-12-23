package org.impala67.app.settings

import androidx.annotation.DrawableRes
import org.impala67.app.R
import uniffi.impala_ffi.SettingsItemDef
import uniffi.impala_ffi.SettingsPlatform
import uniffi.impala_ffi.SettingsSectionDef
import uniffi.impala_ffi.resolveSettingsSection
import uniffi.impala_ffi.searchSettings
import uniffi.impala_ffi.settingsItems
import uniffi.impala_ffi.settingsSections

/**
 * Bereiche, Namen, Erklärtexte und Suche der Einstellungen. Sie stehen für alle drei Versionen im Kern
 * (`core/impala-search/src/settings_catalog.rs`); hier nur der Zugriff und die Symbole.
 */
// funktion: einstellungen.reihenfolge
object SettingsCatalog {
    val sections: List<SettingsSectionDef> by lazy { settingsSections(SettingsPlatform.ANDROID) }
    private val items: Map<String, SettingsItemDef> by lazy { settingsItems(SettingsPlatform.ANDROID).associateBy { it.id } }

    fun item(id: String): SettingsItemDef = items.getValue(id)

    /** Auch frühere IDs und Kurzformen; Unbekanntes führt zur Übersicht. */
    fun section(name: String?): SettingsSectionDef {
        val id = resolveSettingsSection(name.orEmpty(), SettingsPlatform.ANDROID)
        return sections.first { it.id == id }
    }

    fun search(query: String): List<SettingsItemDef> = searchSettings(query, 8u, SettingsPlatform.ANDROID)
}

/** Symbol eines Bereichs (`icon` = Name in web/icons.svg). */
@get:DrawableRes
val SettingsSectionDef.iconRes: Int
    get() = when (icon) {
        "home" -> R.drawable.ic_i_home
        "palette" -> R.drawable.ic_i_palette
        "sparkles" -> R.drawable.ic_i_sparkles
        "graduation" -> R.drawable.ic_i_graduation
        "sync" -> R.drawable.ic_i_sync
        "gear" -> R.drawable.ic_i_gear
        else -> R.drawable.ic_i_sliders
    }
