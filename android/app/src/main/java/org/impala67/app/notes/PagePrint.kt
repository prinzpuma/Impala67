package org.impala67.app.notes

import android.annotation.SuppressLint
import android.content.Context
import android.print.PrintAttributes
import android.print.PrintManager
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import java.io.ByteArrayInputStream
import org.impala67.app.core.ImpalaStore
import org.impala67.app.editor.KATEX_HEAD
import org.impala67.app.editor.MERMAID_HEAD
import uniffi.impala_ffi.ImpalaCore

/** Adresse der Druckansicht; `.invalid` gibt es im Netz nicht, Bilder liefert [PrintView] selbst. */
private const val PRINT_ORIGIN = "https://impala67.invalid/"
private const val MEDIA_PATH = "/media/"

/** Spätestens dann drucken: Ohne Netz und Zwischenspeicher bleiben Formeln als TeX stehen. */
private const val PRINT_TIMEOUT_MS = 20_000L

/** Ladende Druckansicht: Ohne diesen Verweis darf der Speicherbereiniger sie vor dem Drucken abräumen. */
private var printing: PrintView? = null

/**
 * Notiz drucken bzw. als PDF speichern: Das Dokument mit Formeln, Diagrammen und Bildern baut der Kern
 * (gleich in PWA und iPad), eine unsichtbare WebView setzt es und öffnet den Druckdialog des Systems.
 */
// funktion: editor.teilen-pdf
suspend fun printPage(context: Context, store: ImpalaStore, pageId: String, jobName: String) {
    val html = store.write { it.pagePrintHtml(pageId, PRINT_ORIGIN.dropLast(1) + MEDIA_PATH, KATEX_HEAD, MERMAID_HEAD) } ?: return
    printing = PrintView(context, store.core, jobName).also { it.loadDataWithBaseURL(PRINT_ORIGIN, html, "text/html", "utf-8", null) }
}

@SuppressLint("SetJavaScriptEnabled", "ViewConstructor")
private class PrintView(context: Context, private val core: ImpalaCore, private val jobName: String) : WebView(context) {
    private var done = false

    init {
        settings.javaScriptEnabled = true
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        settings.cacheMode = WebSettings.LOAD_CACHE_ELSE_NETWORK
        webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

            // Läuft im Hintergrund, das Lesen aus dem Kern bremst die Oberfläche nicht.
            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
                val url = request.url
                val path = url.path ?: return null
                if (url.host != "impala67.invalid" || !path.startsWith(MEDIA_PATH)) return null
                val file = runCatching { core.file(path.removePrefix(MEDIA_PATH)) }.getOrNull()
                    ?: return WebResourceResponse("text/plain", null, 404, "Not Found", emptyMap(), ByteArrayInputStream(ByteArray(0)))
                return WebResourceResponse(file.mime, null, ByteArrayInputStream(file.bytes))
            }
        }
        // Das Dokument meldet, wenn Formeln, Diagramme und Bilder stehen.
        addJavascriptInterface(object {
            @JavascriptInterface
            fun ready() { post { printNow() } }
        }, "Impala")
        // Nie auf dem Bildschirm: Ohne feste Größe hätte das Dokument beim Setzen keine Breite.
        layout(0, 0, 1200, 1600)
        android.os.Handler(context.mainLooper).postDelayed({ printNow() }, PRINT_TIMEOUT_MS)
    }

    private fun printNow() {
        if (done) return
        done = true
        if (printing === this) printing = null
        val manager = context.getSystemService(Context.PRINT_SERVICE) as PrintManager
        manager.print(jobName, createPrintDocumentAdapter(jobName), PrintAttributes.Builder().build())
    }
}
