package org.impala67.app.settings

import android.text.format.Formatter
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.impala67.app.ImpalaApp
import org.impala67.app.sync.DriveConnect
import org.impala67.app.sync.DriveUi
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space
import uniffi.impala_ffi.BackupOverviewAction
import uniffi.impala_ffi.DriveBackupView
import uniffi.impala_ffi.DriveTone
import uniffi.impala_ffi.backupOverviewView
import uniffi.impala_ffi.driveAccountView
import uniffi.impala_ffi.driveActionState
import uniffi.impala_ffi.driveBackupView
import uniffi.impala_ffi.driveSyncIntervalOptions
import java.time.Instant
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/**
 * Backup-Ampel und -Kachel am Kopf von „Sync & Backup“ (settings-renderer.js `backupStatusHtml`).
 * Zustand und Texte kommen vollständig aus dem Rust-Kern (`driveBackupView`, `backupOverviewView`).
 */
// funktion: einstellungen.backup-ampel, einstellungen.uebersicht-backup
@Composable
fun BackupStatusCard(prefs: DevicePrefs, toast: (String) -> Unit) {
    val app = LocalContext.current.applicationContext as ImpalaApp
    val driveUi by app.drive.ui.collectAsStateWithLifecycle()
    val cloudUi by app.cloudSync.ui.collectAsStateWithLifecycle()
    val lastExportMs by prefs.lastBackup.collectAsStateWithLifecycle(null)
    var backup by remember { mutableStateOf<DriveBackupView?>(null) }
    var tick by remember { mutableIntStateOf(0) }

    val driveActive = driveUi.connected || driveUi.needsLogin
    LaunchedEffect(driveUi.running, driveUi.connected, driveUi.needsLogin, cloudUi.state, tick) {
        val store = app.store.await()
        val cf = app.cloudSync.uploadedSeq()
        backup = withContext(Dispatchers.IO) {
            runCatching {
                driveBackupView(
                    core = store.core,
                    cloudflareUploadedSeq = cf,
                    driveActive = driveActive,
                    nowMs = System.currentTimeMillis().toDouble(),
                )
            }.getOrNull()
        }
        delay(60_000L)
        tick++
    }

    val current = backup ?: return
    val view = remember(current, cloudUi.active, driveActive, driveUi.lastOk, lastExportMs, tick) {
        val sinceLabel = current.unsafeSince?.let { formatSaved(it) ?: it }
        val lastDriveIso = driveUi.lastOk
        val lastDriveLabel = formatSaved(lastDriveIso)
        val lastExportIso = lastExportMs?.let { Instant.ofEpochMilli(it).toString() }
        val lastExportLabel = lastExportMs?.let { formatBackupTime(it) }
        backupOverviewView(
            level = current.level,
            sinceLabel = sinceLabel,
            cloudflare = cloudUi.active,
            drive = driveActive,
            lastDriveIso = lastDriveIso,
            lastDriveLabel = lastDriveLabel,
            lastExportIso = lastExportIso,
            lastExportLabel = lastExportLabel,
            nowMs = System.currentTimeMillis().toDouble(),
        )
    }
    val dot: Color = when (view.tone) {
        DriveTone.OK -> Impala.colors.success
        DriveTone.WARN -> Impala.colors.warn
        DriveTone.IDLE -> Impala.colors.text2
    }

    SettingsCard(Modifier.padding(bottom = Space.s6)) {
        Column(
            Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s3),
            verticalArrangement = Arrangement.spacedBy(Space.s3),
        ) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
                Box(Modifier.padding(top = 6.dp).size(10.dp).clip(CircleShape).background(dot))
                Text(
                    view.text,
                    style = MaterialTheme.typography.titleSmall,
                    modifier = Modifier.padding(start = Space.s3).weight(1f),
                )
            }
            if (view.action == BackupOverviewAction.NOW) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    Button(
                        enabled = !driveUi.running,
                        onClick = {
                            app.cloudSync.syncNow()
                            if (driveUi.connected) app.drive.startSync()
                            toast("Sicherung gestartet.")
                            tick++
                        },
                    ) { Text(view.label ?: "Jetzt sichern") }
                }
            }
        }
    }
}

/**
 * Google Drive (settings-renderer.js `driveContent`). Anmeldung und Ablauf liegen in [org.impala67.app.sync.DriveController];
 * hier nur Anzeige und Eingabe. Meldungen gehen an [toast].
 */
// funktion: einstellungen.drive-meldungen
@Composable
fun DriveSyncGroup(vm: SettingsViewModel, toast: (String) -> Unit) {
    val context = LocalContext.current
    val drive = (context.applicationContext as ImpalaApp).drive
    val ui by drive.ui.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val live = ui.connected && !ui.needsLogin
    val label = remember(ui.connected, ui.needsLogin) { driveActionState(true, ui.connected, ui.needsLogin).label }
    var lastShownNoticeSeq by remember { mutableIntStateOf(ui.noticeSeq) }

    LaunchedEffect(ui.noticeSeq) {
        if (ui.noticeSeq == 0) {
            lastShownNoticeSeq = 0
        } else if (ui.noticeSeq != lastShownNoticeSeq) {
            lastShownNoticeSeq = ui.noticeSeq
            ui.noticeText?.takeIf { it.isNotBlank() }?.let(toast)
        }
    }

    val consent = rememberLauncherForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { result ->
        scope.launch { toastConnect(drive.completeConsent(result.data), toast) }
    }
    val connect: () -> Unit = {
        scope.launch {
            when (val result = drive.connect()) {
                is DriveConnect.NeedsConsent -> consent.launch(IntentSenderRequest.Builder(result.intent).build())
                else -> toastConnect(result, toast)
            }
        }
    }

    SettingsGroup(
        "Google Drive",
        footnote = "Drive nutzt den privaten App-Speicher. Anmelde-Tokens bleiben immer auf dem Gerät.",
    ) {
        DriveStatusBlock(ui)
        ui.message.takeIf { it.isNotBlank() }?.let {
            Text(it, style = MaterialTheme.typography.bodySmall, color = Impala.colors.text2,
                modifier = Modifier.padding(horizontal = Space.s4, vertical = Space.s2))
        }
        if (ui.running) {
            Column(Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s2)) {
                val loaded = if (ui.loadedBytes > 0) "%.1f MB geladen".format(java.util.Locale.GERMAN, ui.loadedBytes / 1_000_000.0) else ""
                val line = listOf(ui.progress, loaded).filter { it.isNotBlank() }.joinToString(" · ")
                if (line.isNotBlank()) {
                    Text(line, style = MaterialTheme.typography.bodySmall, color = Impala.colors.text2)
                }
                val fraction = ui.fraction
                if (fraction != null) {
                    LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth().padding(top = Space.s1))
                } else {
                    LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = Space.s1))
                }
            }
        }
        Row(
            Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s2),
            horizontalArrangement = Arrangement.End,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (ui.connected || ui.needsLogin) {
                OutlinedButton(onClick = { drive.startLogout() }) { Text("Abmelden") }
                Spacer(Modifier.size(Space.s2))
            }
            Button(
                enabled = !ui.running,
                onClick = { if (live) drive.startSync() else connect() },
            ) { Text(label) }
        }

        if (live) {
            SettingsItemRow(
                "drive-restore",
                trailing = {
                    OutlinedButton(enabled = !ui.running, onClick = { drive.startSync(restore = true) }) {
                        Text("Wiederherstellen")
                    }
                },
            )
        }

        val limit = ui.limitBytes
        if (ui.connected && limit != null) {
            fun fmt(bytes: Double?): String = Formatter.formatShortFileSize(context, (bytes ?: 0.0).toLong())
            Text(
                "Speicher: ${fmt(ui.appBytes)} im App-Ordner · ${fmt(ui.usedBytes)} von ${fmt(limit)} belegt",
                style = MaterialTheme.typography.bodySmall,
                color = Impala.colors.text2,
                modifier = Modifier.padding(horizontal = Space.s4, vertical = Space.s2),
            )
        }
        DriveAutomationRows(vm)
    }
}

/** Modus und „Automatisch sichern“ in der Karte „Google Drive“. */
@Composable
private fun DriveAutomationRows(vm: SettingsViewModel) {
    val values by vm.values.collectAsStateWithLifecycle()
    val s = values
    val options = remember { driveSyncIntervalOptions() }
    var menuOpen by remember { mutableStateOf(false) }
    // Der Kern liefert immer eine der Stufen; `null` nur, bis die Einstellungen gelesen sind.
    val current = options.firstOrNull { it.minutes == s?.driveAutoSyncMinutes }

    // Neu gelesen bei jeder Einstellungsänderung (`values`): Mit Cloudflare-Schlüssel sichert Drive nur.
    val context = LocalContext.current
    val modeInfo = remember(values) { (context.applicationContext as ImpalaApp).drive.modeInfo() }
    var modeMenuOpen by remember { mutableStateOf(false) }

    modeInfo?.let { info ->
        val description = when {
            !info.selectable -> "Cloudflare synchronisiert deine Geräte; Drive lädt nur hoch"
            info.mode == "sync" -> "Drive holt auch Änderungen anderer Geräte"
            else -> "Drive lädt nur hoch"
        }
        SettingsItemRow(
            "drive-mode",
            description,
            trailing = {
                Box {
                    TextButton(enabled = info.selectable, onClick = { modeMenuOpen = true }) {
                        Text(if (info.mode == "sync") "Synchronisieren" else "Nur sichern")
                    }
                    DropdownMenu(expanded = modeMenuOpen, onDismissRequest = { modeMenuOpen = false }) {
                        listOf("backup" to "Nur sichern (Backup)", "sync" to "Synchronisieren").forEach { (mode, label) ->
                            DropdownMenuItem(
                                text = { Text(label) },
                                onClick = {
                                    modeMenuOpen = false
                                    vm.setDriveMode(mode)
                                },
                            )
                        }
                    }
                }
            },
        )
    }
    SettingsItemRow(
        "drive-automation",
        trailing = {
            Box {
                TextButton(onClick = { menuOpen = true }) { Text(if (s?.driveSyncAfterChange == true) AFTER_CHANGE else current?.label ?: "…") }
                DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                    DropdownMenuItem(
                        text = { Text(AFTER_CHANGE) },
                        onClick = {
                            menuOpen = false
                            vm.setDriveAfterChange()
                        },
                    )
                    options.forEach { option ->
                        DropdownMenuItem(
                            text = { Text(option.label) },
                            onClick = {
                                menuOpen = false
                                vm.setDriveInterval(option.minutes.toInt(), option.label)
                            },
                        )
                    }
                }
            }
        },
    )
    // TODO(desk): „Tokens über Drive synchronisieren“ (settingsSet syncSecrets) fehlt bewusst: Beim
    // Ausschalten bereinigt die PWA auch alte Drive-Kopien (`impala67_drive_secret_scrub`); das fehlt nativ.
}

private const val AFTER_CHANGE = "Nach jeder Änderung"

/** Ergebnis von „Verbinden“: nur Meldung; ein Zustimmungsfenster startet der Aufrufer. */
private fun toastConnect(result: DriveConnect, toast: (String) -> Unit) {
    when (result) {
        DriveConnect.Done -> toast("Google Drive verbunden.")
        is DriveConnect.Error -> toast(result.message)
        is DriveConnect.NeedsConsent -> Unit
    }
}

/** Statuspunkt, Titel und Beschreibung (Muster von `StatusBlock` in SettingsCloudflare.kt). */
@Composable
private fun DriveStatusBlock(ui: DriveUi) {
    val view = remember(ui.connected, ui.needsLogin, ui.email, ui.lastOk) {
        driveAccountView(true, ui.connected, ui.needsLogin, ui.email, formatSaved(ui.lastOk).orEmpty())
    }
    val dot: Color = when (view.tone) {
        DriveTone.OK -> Impala.colors.accent
        DriveTone.WARN -> Impala.colors.warn
        DriveTone.IDLE -> Impala.colors.text2
    }
    Row(
        Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s3),
        verticalAlignment = Alignment.Top,
    ) {
        Box(Modifier.padding(top = 6.dp).size(10.dp).clip(CircleShape).background(dot))
        Column(Modifier.padding(start = Space.s3).weight(1f)) {
            Text(view.title, style = MaterialTheme.typography.titleSmall)
            Text(view.detail, style = MaterialTheme.typography.bodySmall, color = Impala.colors.text2)
        }
    }
}

private val SAVED_FORMAT = DateTimeFormatter.ofPattern("dd.MM.yyyy, HH:mm")

/** ISO-Zeit des letzten Syncs lokal formatiert; nicht lesbare Werte ergeben `null`. */
private fun formatSaved(iso: String?): String? {
    if (iso.isNullOrBlank()) return null
    val instant = runCatching { OffsetDateTime.parse(iso).toInstant() }.getOrNull()
        ?: runCatching { Instant.parse(iso) }.getOrNull()
        ?: return null
    return SAVED_FORMAT.format(instant.atZone(ZoneId.systemDefault()))
}
