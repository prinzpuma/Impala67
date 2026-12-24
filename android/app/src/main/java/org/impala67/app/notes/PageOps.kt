package org.impala67.app.notes

import android.content.Context
import android.net.Uri
import android.print.PrintAttributes
import android.print.PrintManager
import android.webkit.WebView
import android.webkit.WebViewClient
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore
import uniffi.impala_ffi.ImpalaCore

/** Ein Ziel im Verschieben-Dialog: Arbeitsbereich (`pageId` null) oder Seite. */
data class MoveTarget(val label: String, val depth: Int, val workspaceId: String, val pageId: String?)

/**
 * Seite samt Unterseiten duplizieren (Kern `duplicate_page`, gleich in PWA und iPad): Kopie neben dem
 * Original mit „(Kopie)“. Liefert ihre ID, `null` wenn es die Seite nicht gibt.
 */
suspend fun duplicatePage(store: ImpalaStore, pageId: String): String? =
    runCatching { store.write { it.duplicatePage(pageId, null, null) } }.getOrNull()

/** Dateiname wie `exportPageMd` in web/extras.js. */
fun markdownFileName(title: String): String =
    uniffi.impala_ffi.safeFileName(title, "Seite") + ".md"

/** Inhalt der Markdown-Datei: Titel als Überschrift, dann der Text (wie web/extras.js). */
fun markdownText(title: String, content: String): String = "# $title\n\n$content"

/** Interner Link auf eine Seite; wie in der PWA `#<id>`. */
fun internalLink(pageId: String): String = "#$pageId"

/** Alle Ziele für „Verschieben nach…“ (Arbeitsbereich oder Seite, ohne die Seite und ihren Unterbaum). */
fun moveTargets(core: ImpalaCore, pageId: String): List<MoveTarget> {
    val excluded = core.pageSubtree(pageId).toSet()
    // Alle Kinderlisten auf einmal: `childrenOf` je Knoten durchsuchte jedes Mal alle Seiten.
    val children = core.pageChildrenIndex().associate { (it.parentId to it.workspaceId) to it.pages }
    val out = mutableListOf<MoveTarget>()
    fun walk(parentId: String?, wsId: String, depth: Int) {
        for (p in children[parentId to wsId].orEmpty()) {
            if (p.id in excluded) continue
            out += MoveTarget(pageTitle(p), depth, wsId, p.id)
            walk(p.id, wsId, depth + 1)
        }
    }
    for (ws in core.workspaces()) {
        out += MoveTarget(ws.name, 0, ws.id, null)
        walk(null, ws.id, 1)
    }
    return out
}

/** Druckbares HTML mit Absätzen (Leerzeilen trennen, Zeilenumbrüche bleiben). Kein Markdown-Rendering. */
fun printableHtml(heading: String, content: String): String {
    fun esc(s: String) = s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
    val paragraphs = content.split(Regex("\n\\s*\n")).filter { it.isNotBlank() }
        .joinToString("") { "<p>${esc(it.trim()).replace("\n", "<br>")}</p>" }
    return "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>" +
        "body{font:15px/1.6 sans-serif;color:#111;margin:24px}p{margin:0 0 12px}" +
        "</style></head><body><h1>${esc(heading)}</h1>$paragraphs</body></html>"
}

/** Ladende Druckansicht: Ohne diesen Verweis darf der Speicherbereiniger sie vor `onPageFinished` abräumen. */
private var printing: WebView? = null

/** Druckdialog des Systems für [html]; die unsichtbare WebView lädt es und druckt, sobald sie fertig ist. */
fun printPage(context: Context, jobName: String, html: String) {
    val web = WebView(context)
    web.webViewClient = object : WebViewClient() {
        override fun onPageFinished(view: WebView, url: String?) {
            if (printing === view) printing = null
            val manager = context.getSystemService(Context.PRINT_SERVICE) as PrintManager
            manager.print(jobName, view.createPrintDocumentAdapter(jobName), PrintAttributes.Builder().build())
        }
    }
    printing = web
    web.loadDataWithBaseURL(null, html, "text/html", "utf-8", null)
}

/** Schreibt [text] (UTF-8) in eine vom Nutzer gewählte Datei (Storage Access Framework). */
suspend fun writeText(context: Context, uri: Uri, text: String) = withContext(Dispatchers.IO) {
    context.contentResolver.openOutputStream(uri)?.use { it.write(text.toByteArray()) }
}
