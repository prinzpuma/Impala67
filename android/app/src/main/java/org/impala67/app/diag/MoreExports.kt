package org.impala67.app.diag

import android.content.Context
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.impala67.app.ImpalaApp
import org.impala67.app.settings.SettingsItemRow
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate

/** Lerndaten als JSON (Karte „Für Entwickler“). */
@Composable
fun LearningExportRow() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val learn = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        if (uri != null) scope.launch { toast(context, write(context, uri) { learningJson(context).toByteArray() }, "Lerndaten exportiert.") }
    }
    SettingsItemRow("export-learning") {
        OutlinedButton({ learn.launch("impala67-lerndaten-${LocalDate.now()}.json") }) { Text("Exportieren") }
    }
}

private fun toast(context: Context, ok: Boolean, done: String) =
    Toast.makeText(context, if (ok) done else "Export fehlgeschlagen.", Toast.LENGTH_SHORT).show()

private suspend fun write(context: Context, uri: Uri, bytes: suspend () -> ByteArray): Boolean = runCatching {
    val data = bytes()
    withContext(Dispatchers.IO) { context.contentResolver.openOutputStream(uri, "wt")!!.use { it.write(data) } }
}.isSuccess

/** Lerndaten wie `TELE.exportDump`: Karten-Lernstand, Bewertungen, Telemetrie und Lernsitzungen. */
private suspend fun learningJson(context: Context): String {
    val store = (context.applicationContext as ImpalaApp).store.await()
    return store.write { core ->
        val base = JSONObject(core.learningStatsJson())
        val sessions = JSONArray()
        core.learningSessions().forEach { s ->
            sessions.put(
                JSONObject().put("id", s.id).put("startedAt", s.startedAt).put("endedAt", s.endedAt)
                    .put("durationSeconds", s.durationSeconds.toLong()).put("category", s.category).put("sourceId", s.sourceId),
            )
        }
        base.put("learningSessions", sessions).put("exportedAt", java.time.Instant.now().toString()).toString(2)
    }
}
