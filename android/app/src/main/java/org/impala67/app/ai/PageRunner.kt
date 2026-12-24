package org.impala67.app.ai

import android.annotation.SuppressLint
import android.content.Context
import android.webkit.JavascriptInterface
import android.webkit.WebView
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** Länger zeichnet auch ein langsames Gerät nicht an einer Seite. */
private const val TIMEOUT_MS = 20_000L

/**
 * Lädt eine vom Kern erzeugte Seite in eine unsichtbare WebView und liefert den Text, den sie über
 * `Impala.fertig` meldet (Bild einer Arbeitsblatt-Seite, `impala_heft::worksheet_page`).
 */
// funktion: heft.arbeitsblatt
@SuppressLint("SetJavaScriptEnabled")
internal suspend fun pageResult(context: Context, html: String): String? = withContext(Dispatchers.Main) {
    val done = CompletableDeferred<String>()
    val web = WebView(context)
    try {
        web.settings.javaScriptEnabled = true
        web.settings.allowFileAccess = false
        web.settings.allowContentAccess = false
        web.addJavascriptInterface(object {
            @JavascriptInterface
            fun fertig(text: String) { done.complete(text) }
        }, "Impala")
        web.loadDataWithBaseURL("https://impala67.invalid/", html, "text/html", "utf-8", null)
        withTimeoutOrNull(TIMEOUT_MS) { done.await() }?.ifEmpty { null }
    } finally {
        web.destroy()
    }
}
