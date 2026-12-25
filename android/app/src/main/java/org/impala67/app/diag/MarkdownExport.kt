package org.impala67.app.diag

import android.content.Context
import android.net.Uri
import android.util.Log
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.impala67.app.ImpalaApp
import org.impala67.app.core.ImpalaStore
import org.impala67.app.heft.exportHeftPages
import org.impala67.app.settings.SettingsItemRow
import org.impala67.app.ui.theme.Impala
import uniffi.impala_ffi.HeftPdfFile
import uniffi.impala_ffi.WorkspaceInfo
import uniffi.impala_ffi.safeFileName
import java.io.File

/**
 * „Als Markdown exportieren“ je Arbeitsbereich (Karte „Dateien“): ein ZIP mit den Notizen, ihren Bildern, Videos
 * und PDFs und den Heften als PDF. Aufbau und Verweise kommen aus dem Kern (`exportMarkdownZip`).
 */
@Composable
fun MarkdownExportRow() {
    val context = LocalContext.current
    val ink = Impala.colors.accent
    var menu by remember { mutableStateOf(false) }
    var status by remember { mutableStateOf<String?>(null) }
    // Saveable: Das System kann die Activity während der Dateiauswahl neu erzeugen.
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    val spaces by produceState(emptyList<WorkspaceInfo>()) {
        value = (context.applicationContext as ImpalaApp).store.await().write { it.workspaces() }
    }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/zip")) { uri ->
        val id = chosen
        chosen = null
        // Im Bereich der App: Wer die Einstellungen schließt, bekommt trotzdem eine ganze Datei.
        if (uri != null && id != null) (context.applicationContext as ImpalaApp).scope.launch(Dispatchers.Main) {
            status = "Wird erstellt …"
            val message = try {
                exportTo(context, uri, id, ink) { status = it }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.e("Impala67", "Markdown-Export fehlgeschlagen", e)
                "Export fehlgeschlagen."
            } finally {
                status = null
            }
            Toast.makeText(context, message, Toast.LENGTH_SHORT).show()
        }
    }
    fun pick(space: WorkspaceInfo) {
        chosen = space.id
        save.launch(safeFileName(space.name, "Ordner") + ".zip")
    }
    SettingsItemRow("export-markdown", status) {
        Box {
            OutlinedButton({ if (spaces.size == 1) pick(spaces[0]) else menu = true }, enabled = status == null && spaces.isNotEmpty()) { Text("Exportieren") }
            DropdownMenu(menu, { menu = false }, containerColor = Impala.colors.menu) {
                spaces.forEach { space -> DropdownMenuItem({ Text(space.name) }, { menu = false; pick(space) }) }
            }
        }
    }
}

/** Baut das ZIP im Cache und kopiert es an die gewählte Stelle; liefert die Meldung für den Nutzer. */
private suspend fun exportTo(context: Context, uri: Uri, workspaceId: String, ink: Color, onStatus: (String) -> Unit): String {
    val store = (context.applicationContext as ImpalaApp).store.await()
    val dir = File(context.cacheDir, "markdown-export")
    try {
        withContext(Dispatchers.IO) { dir.deleteRecursively(); dir.mkdirs() }
        val hefte = heftPdfs(context, store, workspaceId, dir, ink, onStatus)
        onStatus("Wird erstellt …")
        return withContext(Dispatchers.IO) {
            val zip = File(dir, "export.zip")
            val any = store.core.exportMarkdownZip(workspaceId, zip.path, hefte)
            if (any) {
                context.contentResolver.openOutputStream(uri, "wt")!!.use { out -> zip.inputStream().use { it.copyTo(out) } }
                "Notizen als Markdown exportiert."
            } else {
                // Die Dateiauswahl hat die leere Datei schon angelegt.
                runCatching { android.provider.DocumentsContract.deleteDocument(context.contentResolver, uri) }
                "Dieser Ordner hat keine Seiten."
            }
        }
    } finally {
        withContext(kotlinx.coroutines.NonCancellable + Dispatchers.IO) { dir.deleteRecursively() }
    }
}

/** Zeichnet die Hefte des Bereichs als PDF nach [dir]; leere Hefte lässt der Export weg. */
private suspend fun heftPdfs(context: Context, store: ImpalaStore, workspaceId: String, dir: File, ink: Color, onStatus: (String) -> Unit): List<HeftPdfFile> {
    val ids = store.write { it.markdownExportHefte(workspaceId) }
    return ids.mapIndexedNotNull { n, id ->
        val pages = store.write { it.heftPageIds(id) }
        if (pages.isEmpty()) return@mapIndexedNotNull null
        val pdf = exportHeftPages(context, store, id, pages, "heft", pdf = true, ink) { onStatus("Heft ${n + 1} von ${ids.size}: $it") }.first()
        // `exportHeftPages` leert seinen Ordner beim nächsten Aufruf.
        val kept = File(dir, "$n.pdf")
        withContext(Dispatchers.IO) { if (!pdf.renameTo(kept)) pdf.copyTo(kept, overwrite = true) }
        HeftPdfFile(id, kept.path)
    }
}
