package org.impala67.app.settings

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle

/** App (settings-renderer.js `renderApp`): Speicher und Version, Entwickler, Löschen. */
@Composable
fun AppSettings(vm: SettingsViewModel, prefs: DevicePrefs) {
    val impalaScanner by prefs.impalaScanner.collectAsStateWithLifecycle(false)
    val version = appVersion()

    SettingsGroup("Speicher & Version", footnote = "Updates kommen als APK aus den GitHub-Releases. Deine Daten bleiben beim Installieren erhalten.") {
        StorageRow(vm)
        UpdateRow(version)
        SettingsItemSwitch("scanner", impalaScanner) { vm.setPref { setImpalaScanner(it) } }
    }
    // MCP-Live-Bridge entfällt nativ (PORTING § 8).
    org.impala67.app.diag.ProfilerGroup(prefs, version)
    // Löschen bewusst ganz unten und zugeklappt, damit niemand beim Scrollen hineinläuft.
    DangerZoneGroup(vm)
}

/** Versionsname aus dem Paket (ohne BuildConfig). */
@Suppress("DEPRECATION")
@Composable
private fun appVersion(): String {
    val context: Context = LocalContext.current
    return remember(context) {
        runCatching {
            val info = if (Build.VERSION.SDK_INT >= 33) {
                context.packageManager.getPackageInfo(context.packageName, PackageManager.PackageInfoFlags.of(0))
            } else {
                context.packageManager.getPackageInfo(context.packageName, 0)
            }
            info.versionName
        }.getOrNull() ?: "unbekannt"
    }
}
