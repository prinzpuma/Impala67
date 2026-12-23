package org.impala67.app.library

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import androidx.core.content.FileProvider
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore

/**
 * Schreibt die PDF-Bytes des Kerns nach `cacheDir/pdf/<Datei-ID>/<Titel>.pdf`. `null`, solange der Kern die Datei
 * noch nicht hat (wie in der PWA: „PDF wird geladen…“).
 */
suspend fun cachePdf(context: Context, store: ImpalaStore, fileId: String, title: String): File? {
    val data = store.write { it.file(fileId) } ?: return null
    return withContext(Dispatchers.IO) {
        // Ordner je Datei: Zwei PDFs mit gleichem Titel überschrieben sich sonst.
        val dir = File(context.cacheDir, "pdf/" + uniffi.impala_ffi.safeFileName(fileId, "datei")).apply { mkdirs() }
        val name = uniffi.impala_ffi.safeFileName(title, "Dokument")
        // Ersetzen statt überschreiben: Eine offene Ansicht liest ihre Fassung ungestört weiter.
        val part = File.createTempFile("pdf", ".part", dir).apply { writeBytes(data.bytes) }
        File(dir, "$name.pdf").also { if (!part.renameTo(it)) { part.delete(); error("PDF konnte nicht gespeichert werden") } }
    }
}

/** Öffnet die Datei mit einer externen PDF-App. `false`, wenn keine App sie öffnen kann. */
fun openPdfExternally(context: Context, file: File): Boolean {
    // Authority wie im Manifest; `cache-path` in res/xml/file_paths.xml deckt cacheDir ab.
    val uri = FileProvider.getUriForFile(context, context.packageName + ".fileprovider", file)
    val intent = Intent(Intent.ACTION_VIEW)
        .setDataAndType(uri, "application/pdf")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    return try {
        context.startActivity(intent)
        true
    } catch (e: ActivityNotFoundException) {
        false
    }
}
