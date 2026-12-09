package org.impala67.app.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space
import uniffi.impala_ffi.AiStatusAction
import uniffi.impala_ffi.AiStatusSource
import uniffi.impala_ffi.AiStatusView
import uniffi.impala_ffi.AiTone
import uniffi.impala_ffi.aiStatus

/**
 * Status-Kopf der KI-Seite (settings-renderer.js `aiStatusSettings`, Zustand aus dem Kern `aiStatus`):
 * bereit / nicht erreichbar / Einrichtung fehlt, genau ein nächster Schritt und „Erneut prüfen“.
 * Erreichbar heißt hier: Die Modelle der Quellen ließen sich laden.
 */
// funktion: einstellungen.ki-status
@Composable
fun AiStatusHero(vm: SettingsViewModel, s: SettingsValues, syncKey: Boolean, onOpen: (String) -> Unit, onEditSource: (String) -> Unit) {
    val list by vm.models.collectAsStateWithLifecycle()
    val v = aiStatusOf(s, list, syncKey)
    val c = Impala.colors
    val dot = aiToneColor(v.tone)
    SettingsGroup("Status") {
        Row(Modifier.fillMaxWidth().padding(horizontal = Space.s4, vertical = Space.s3), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(10.dp).clip(CircleShape).background(dot))
            Column(Modifier.weight(1f).padding(start = Space.s3)) {
                Text(v.title, style = MaterialTheme.typography.titleSmall)
                Text(v.detail, style = MaterialTheme.typography.bodySmall, color = c.text2)
            }
        }
        Row(
            Modifier.fillMaxWidth().padding(start = Space.s4, end = Space.s4, bottom = Space.s3),
            horizontalArrangement = Arrangement.spacedBy(Space.s2),
        ) {
            val label = v.actionLabel
            when (val action = v.action) {
                is AiStatusAction.SetupSync -> if (label != null) Button(onClick = { onOpen("sync") }) { Text(label) }
                is AiStatusAction.EditSource -> if (label != null) Button(onClick = { onEditSource(action.sourceId) }) { Text(label) }
                null -> Unit
            }
            OutlinedButton(enabled = !list.loading, onClick = vm::loadModels) { Text("Erneut prüfen") }
        }
    }
}

/** Zustand der aktiven Quelle aus dem Kern; erreichbar = die Modelle der Quellen ließen sich laden. */
fun aiStatusOf(s: SettingsValues, list: ModelList, syncKey: Boolean): AiStatusView {
    val active = s.providers.firstOrNull { it.id == s.providerId } ?: s.providers.firstOrNull()
    val online = when {
        list.loading -> null
        list.error != null -> false
        list.models.isEmpty() -> null
        else -> true
    }
    return aiStatus(active?.let { AiStatusSource(it.id, it.name, it.base, it.key.isNotEmpty()) }, s.model, online, syncKey)
}

/** Farbe des Zustandspunkts. */
@Composable
fun aiToneColor(tone: AiTone): Color = when (tone) {
    AiTone.OK -> Impala.colors.success
    AiTone.WARN -> Impala.colors.warn
    AiTone.BAD -> Impala.colors.danger
    AiTone.IDLE -> Impala.colors.text2
    AiTone.BUSY -> Impala.colors.accent
}
