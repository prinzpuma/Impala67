package org.impala67.app.ai

import android.annotation.SuppressLint
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import android.util.Log
import java.io.File
import org.impala67.app.core.ImpalaStore
import org.impala67.app.heft.scan.pdfTextSupported
import uniffi.impala_ffi.SemanticSearch

/** Eingebetteter Text je Seite (Seiten ohne Text bleiben leer); `null`, wenn dieses Android ihn nicht lesen kann. */
@SuppressLint("NewApi")
fun pdfPageTexts(renderer: PdfRenderer): List<String>? {
    if (!pdfTextSupported()) return null
    return List(renderer.pageCount) { i ->
        renderer.openPage(i).use { page -> page.textContents.joinToString("\n") { it.text }.trim() }
    }
}

/** PDFs ohne Volltext auslesen, damit Suche und KI ihren Inhalt finden (PWA: `web/pdfs.js`). Blockiert. */
fun indexPdfTexts(store: ImpalaStore, search: SemanticSearch, cacheDir: File) {
    if (!pdfTextSupported()) return
    for (id in search.pdfsWithoutText()) {
        // Ein kaputtes oder geschütztes PDF darf die übrigen nicht aufhalten.
        runCatching {
            val bytes = store.core.file(id)?.bytes ?: return@runCatching
            val file = File.createTempFile("index", ".pdf", cacheDir)
            try {
                file.writeBytes(bytes)
                val pages = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY).use { fd ->
                    PdfRenderer(fd).use(::pdfPageTexts)
                }
                if (pages != null) search.storePdfPages(id, pages)
            } finally {
                file.delete()
            }
        }.onFailure { Log.w("Impala67", "PDF-Text nicht gelesen: $id", it) }
    }
}
