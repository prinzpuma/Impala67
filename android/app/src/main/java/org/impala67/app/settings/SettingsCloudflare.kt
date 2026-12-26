package org.impala67.app.settings

import android.content.ClipData
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.launch
import org.impala67.app.ImpalaApp
import org.impala67.app.sync.CloudSyncUi
import org.impala67.app.sync.SyncProgress
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space
import uniffi.impala_ffi.SyncUiState
import uniffi.impala_ffi.parseSyncPairing
import uniffi.impala_ffi.syncUiButton

/**
 * Cloudflare Live-Sync (settings-renderer.js `cloudflareContent`). Der Ablauf liegt im Rust-Kern;
 * hier nur Anzeige und Eingabe über [CloudSyncController]. Meldungen gehen an [toast].
 */
@Composable
fun CloudflareSyncGroup(toast: (String) -> Unit) {
    val cloud = (LocalContext.current.applicationContext as ImpalaApp).cloudSync
    val ui by cloud.ui.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboard.current
    var url by remember(ui.url) { mutableStateOf(ui.url) }
    var syncKey by remember(ui.syncKey) { mutableStateOf(ui.syncKey) }
    var confirmPurge by remember { mutableStateOf(false) }
    var showPairing by remember { mutableStateOf(false) }
    var decodingQr by remember { mutableStateOf(false) }
    val context = LocalContext.current
    val busy = ui.state == SyncUiState.CONNECTING || ui.state == SyncUiState.SYNCING
    suspend fun applyPairing(text: String) {
        val pairing = parseSyncPairing(text) ?: return toast("Ungültige Verbindungsdaten im QR-Code.")
        url = pairing.url
        syncKey = pairing.key
        toast("Kopplungscode erkannt. Verbinde…")
        val error = cloud.configure(pairing.url, pairing.key)
        toast(if (error == null) "Cloudflare-Sync erfolgreich gekoppelt!" else "Verbindung fehlgeschlagen. Bitte URL und Schlüssel prüfen.")
    }
    val pickQrImage = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            decodingQr = true
            try {
                when (val result = decodeQrImport(context, uri)) {
                    is QrDecodeResult.Unreadable -> toast("Bild konnte nicht geladen werden.")
                    is QrDecodeResult.NotFound -> toast("Kein QR-Code im Bild gefunden.")
                    is QrDecodeResult.Found -> applyPairing(result.text)
                }
            } finally {
                decodingQr = false
            }
        }
    }
    // Andere URL oder anderer Schlüssel eingetippt: neu verbinden, sonst liefe der Sync still mit den alten Daten weiter.
    val edited = url.trim() != ui.url.trim() || syncKey.trim() != ui.syncKey.trim()
    val syncOnly = ui.active && !edited
    // Leer bis der Kern geladen ist: `ui.label` kommt aus derselben Quelle.
    val button = remember(ui.state, ui.label.isEmpty(), edited, syncKey.isBlank()) {
        if (ui.label.isEmpty()) null else syncUiButton(if (edited) SyncUiState.DISCONNECTED else ui.state, syncKey.isNotBlank())
    }

    SettingsGroup(
        "Cloudflare Live-Sync",
        footnote = "Ende-zu-Ende verschlüsselt (AES-GCM, 256 Bit). Der Server sieht nie Klartext.",
    ) {
        StatusBlock(ui)
        Row(
            Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s2),
            horizontalArrangement = Arrangement.End,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // Auch bei einem Fehler (Server nicht erreichbar), sonst ließe sich die Kopplung dann nicht lösen.
            if (ui.state != SyncUiState.DISCONNECTED) {
                OutlinedButton(onClick = { scope.launch { cloud.disconnect() } }) { Text("Trennen") }
                Spacer(Modifier.size(Space.s2))
            }
            Button(
                enabled = !busy && button != null,
                onClick = {
                    if (syncOnly) {
                        cloud.syncNow()
                    } else {
                        scope.launch { cloud.configure(url, syncKey)?.let(toast) }
                    }
                },
            ) { Text(button?.label.orEmpty()) }
        }

        ui.progress?.takeIf { ui.state == SyncUiState.SYNCING && it.total > 0 }?.let { ProgressBlock(it) }

        OutlinedTextField(
            value = url,
            onValueChange = { url = it },
            label = { Text("Cloudflare Worker URL") },
            placeholder = { Text("https://impala67-sync.<account>.workers.dev") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s2),
        )
        OutlinedTextField(
            value = syncKey,
            onValueChange = { syncKey = it },
            label = { Text("Sync-Schlüssel (E2EE)") },
            placeholder = { Text("impala-xxxx-xxxx-xxxx-xxxx") },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            modifier = Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s2),
        )
        // QR-Kopplung wie settings.js (`handleCfScanPairing`, `handleCfPairing`).
        FlowRow(
            Modifier.fillMaxWidth().padding(horizontal = Space.s4),
            horizontalArrangement = Arrangement.spacedBy(Space.s2, Alignment.End),
            verticalArrangement = Arrangement.spacedBy(Space.s2),
        ) {
            OutlinedButton(enabled = !busy && !decodingQr, onClick = {
                scope.launch {
                    val text = scanQrCode(context) ?: return@launch
                    applyPairing(text)
                }
            }) { Text("QR-Code scannen") }
            OutlinedButton(enabled = !busy && !decodingQr, onClick = {
                pickQrImage.launch("image/*")
            }) { Text("QR aus Foto / Screenshot") }
            if (url.isNotBlank() && syncKey.isNotBlank()) {
                OutlinedButton(onClick = { showPairing = true }) { Text("Gerät koppeln (QR-Code)") }
            }
        }
        if (syncKey.isBlank()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = Space.s4), horizontalArrangement = Arrangement.End) {
                OutlinedButton(onClick = {
                    syncKey = cloud.newKey()
                    toast("Neuer Sync-Schlüssel generiert. Kopiere ihn auf deine anderen Geräte!")
                }) { Text("Schlüssel erzeugen") }
            }
        } else {
            Row(Modifier.fillMaxWidth().padding(horizontal = Space.s4), horizontalArrangement = Arrangement.End) {
                OutlinedButton(onClick = {
                    scope.launch {
                        clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("Sync-Schlüssel", syncKey.trim())))
                        toast("Sync-Schlüssel in die Zwischenablage kopiert.")
                    }
                }) { Text("Schlüssel kopieren") }
            }
        }

        SettingsRow(
            "Cloud-Speicher",
            "Verwendeter Speicherplatz auf deinem Cloudflare Sync-Server",
            trailing = { Text(ui.usage, style = MaterialTheme.typography.bodyMedium, color = Impala.colors.text2) },
        )
        if (ui.configured) {
            SettingsRow(
                "Cloud-Daten löschen",
                "Löscht den synchronisierten Datenstand auf dem Cloudflare-Server",
                trailing = {
                    TextButton(
                        onClick = { confirmPurge = true },
                        colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                    ) { Text("Cloud-Stand leeren") }
                },
            )
        }
    }

    if (showPairing) CfPairingDialog(url.trim(), syncKey.trim(), toast) { showPairing = false }

    if (confirmPurge) {
        AlertDialog(
            onDismissRequest = { confirmPurge = false },
            title = { Text("Cloud-Daten löschen") },
            text = {
                Text("Möchtest du wirklich alle synchronisierten Daten auf dem Cloudflare-Server löschen?\n\n" +
                    "Deine lokalen Daten auf diesem Gerät bleiben vollständig erhalten.")
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        confirmPurge = false
                        scope.launch { cloud.resetCloud()?.let(toast) }
                    },
                    colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                ) { Text("Cloud leeren") }
            },
            dismissButton = { TextButton(onClick = { confirmPurge = false }) { Text("Abbrechen") } },
        )
    }
}

/** „Verbindung unterbrochen“ (`SyncPhase::Retrying`) oder „Offline · wartet“ (`SyncPhase::Offline`) vom Kern. */
private fun CloudSyncUi.isInterrupted(): Boolean =
    label == "Verbindung unterbrochen" || label == "Offline · wartet"

/** Statuspunkt, Titel und Beschreibung. */
// funktion: einstellungen.cloudflare-zustand
@Composable
private fun StatusBlock(ui: CloudSyncUi) {
    val interrupted = ui.isInterrupted()
    val dot: Color = when {
        interrupted -> Impala.colors.warn
        ui.state == SyncUiState.CONNECTED -> Impala.colors.accent
        ui.state == SyncUiState.CONNECTING || ui.state == SyncUiState.SYNCING -> Impala.colors.warn
        ui.state == SyncUiState.ERROR -> MaterialTheme.colorScheme.error
        else -> Impala.colors.text2
    }
    Row(
        Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s3),
        verticalAlignment = Alignment.Top,
    ) {
        Box(Modifier.padding(top = 6.dp).size(10.dp).clip(CircleShape).background(dot))
        Column(Modifier.padding(start = Space.s3).weight(1f)) {
            Text(ui.label, style = MaterialTheme.typography.titleSmall)
            Text(ui.detail, style = MaterialTheme.typography.bodySmall, color = Impala.colors.text2)
            if (interrupted) {
                Text(
                    "Lokale Änderungen bleiben gespeichert und werden automatisch nachgesendet.",
                    style = MaterialTheme.typography.bodySmall,
                    color = Impala.colors.warn,
                    modifier = Modifier.padding(top = Space.s1),
                )
            }
        }
    }
}

/** Fortschritt eines laufenden Durchgangs: Etikett und Prozent darüber, dann der Balken. */
@Composable
private fun ProgressBlock(progress: SyncProgress) {
    Column(Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s2)) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(
                progress.label.ifBlank { "Synchronisiere …" },
                style = MaterialTheme.typography.bodySmall,
                color = Impala.colors.text2,
            )
            Text("${progress.percent} %", style = MaterialTheme.typography.bodySmall, color = Impala.colors.text2)
        }
        LinearProgressIndicator(
            progress = { progress.percent / 100f },
            modifier = Modifier.fillMaxWidth().padding(top = Space.s1),
        )
    }
}
