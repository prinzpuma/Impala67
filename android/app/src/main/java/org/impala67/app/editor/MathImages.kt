package org.impala67.app.editor

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color as AndroidColor
import android.os.SystemClock
import android.util.LruCache
import android.view.View
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.ui.graphics.asImageBitmap
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewOutcomeReceiver
import androidx.webkit.WebViewStartUpConfig
import androidx.webkit.WebViewStartUpResult
import androidx.webkit.WebViewStartupException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.asExecutor
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.coroutines.yield
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.roundToInt

/** Eine Formel in genau einem Aussehen. [maxWidth] (dp) begrenzt nur Formelblöcke; Größen in CSS-Pixeln = dp. */
internal data class MathKey(
    val tex: String,
    val block: Boolean,
    val fontPx: Float,
    val color: Int,
    val hint: Int,
    val maxWidth: Int,
    val density: Float,
    val fontScale: Float,
)

/** Fertig gesetzte Formel; Maße in dp. */
internal class MathImage(val bitmap: Bitmap, val width: Float, val height: Float) {
    val image = bitmap.asImageBitmap()
}

/**
 * Formeln als Bilder. Früher hatte jede Formel ihre eigene WebView: Eine Notiz mit zwanzig Formeln startete
 * zwanzig kleine Browser, die beim Scrollen immer wieder neu entstanden. Jetzt setzt eine einzige unsichtbare
 * WebView alle Formeln gemeinsam, und die Notiz zeigt nur noch Bilder. Nur vom Hauptthread aufrufen.
 */
internal object MathImages {
    private const val CACHE_BYTES = 32 shl 20
    private val cache = object : LruCache<MathKey, MathImage>(CACHE_BYTES) {
        override fun sizeOf(key: MathKey, value: MathImage) = value.bitmap.allocationByteCount
    }
    private val waiting = LinkedHashMap<MathKey, CompletableDeferred<MathImage?>>()
    private var setter: MathSetter? = null

    fun peek(key: MathKey): MathImage? = cache[key]

    /** `null`: So nicht darstellbar (zu hoch, WebView gestört); dann hilft die einzelne WebView ([RichBlock]). */
    suspend fun load(activity: Activity, key: MathKey): MathImage? {
        cache[key]?.let { return it }
        val result = waiting.getOrPut(key) { CompletableDeferred() }
        val current = setter?.takeIf { it.activity === activity && !it.closed }
            ?: MathSetter(activity).also { setter?.close(); setter = it }
        current.wake()
        return result.await()
    }

    /** Die zuletzt angefragten zuerst: Beim schnellen Scrollen sind das die sichtbaren. */
    fun next(count: Int): List<MathKey> = waiting.keys.toList().takeLast(count)

    fun finish(key: MathKey, image: MathImage?, keep: Boolean) {
        if (image != null && keep) cache.put(key, image)
        waiting.remove(key)?.complete(image)
    }

    fun failAll() {
        val open = waiting.values.toList()
        waiting.clear()
        open.forEach { it.complete(null) }
    }

    fun trim() = cache.evictAll()

    /** WebView-Technik im Hintergrund laden: Beim ersten Mal hielt sie sonst die Oberfläche an. */
    fun warmUp(context: Context) {
        val config = WebViewStartUpConfig.Builder(Dispatchers.IO.asExecutor()).build()
        WebViewCompat.startUpWebView(
            context.applicationContext,
            config,
            object : WebViewOutcomeReceiver<WebViewStartUpResult, WebViewStartupException> {
                override fun onResult(result: WebViewStartUpResult) = Unit
                override fun onError(error: WebViewStartupException) = Unit
            },
        )
    }
}

/** Die eine WebView: setzt mehrere Formeln untereinander und zeichnet jede in ihr Bild. */
@SuppressLint("SetJavaScriptEnabled")
private class MathSetter(val activity: Activity) {
    var closed = false
        private set
    private val scope = MainScope()
    private val born = SystemClock.elapsedRealtime()
    private val ready = CompletableDeferred<Unit>()
    private var answer: CompletableDeferred<JSONObject>? = null
    private var job: Job? = null
    private val density = activity.resources.displayMetrics.density
    private val web = WebView(activity)

    init {
        web.setBackgroundColor(AndroidColor.TRANSPARENT)
        web.isVerticalScrollBarEnabled = false
        web.isHorizontalScrollBarEnabled = false
        web.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        // Unsichtbar, aber im Fenster: So bekommt sie ein Layout und meldet, wann sie fertig gezeichnet ist.
        web.visibility = View.INVISIBLE
        web.settings.javaScriptEnabled = true
        web.settings.allowFileAccess = false
        web.settings.allowContentAccess = false
        web.settings.cacheMode = android.webkit.WebSettings.LOAD_CACHE_ELSE_NETWORK
        web.webViewClient = object : WebViewClient() {
            override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                close()
                MathImages.failAll()
                return true
            }
        }
        web.addJavascriptInterface(object {
            @JavascriptInterface
            fun ready() { ready.complete(Unit) }

            @JavascriptInterface
            fun drawn(json: String) { web.post { answer?.complete(JSONObject(json)) } }
        }, "Impala")
        web.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(v: View) = Unit
            override fun onViewDetachedFromWindow(v: View) { v.post { close() } }
        })
        val size = (VIEW_DP * density).roundToInt()
        activity.findViewById<ViewGroup>(android.R.id.content).addView(web, 0, ViewGroup.LayoutParams(size, size))
        web.loadDataWithBaseURL("https://impala67.invalid/", PAGE, "text/html", "utf-8", null)
    }

    fun close() {
        if (closed) return
        closed = true
        scope.cancel()
        (web.parent as? ViewGroup)?.removeView(web)
        web.destroy()
    }

    fun wake() {
        if (job?.isActive == true) return
        job = scope.launch {
            withTimeoutOrNull(TIMEOUT_MS) { ready.await() }
            while (true) {
                // Alle Formeln eines Bildschirms fragen im selben Moment an: gemeinsam setzen.
                yield()
                val batch = MathImages.next(BATCH)
                if (batch.isEmpty()) break
                if (!set(batch)) {
                    close()
                    MathImages.failAll()
                    break
                }
            }
        }
    }

    private suspend fun set(batch: List<MathKey>): Boolean {
        val reply = CompletableDeferred<JSONObject>().also { answer = it }
        val items = JSONArray()
        for (k in batch) {
            items.put(
                JSONObject().put("tex", k.tex).put("block", k.block).put("px", k.fontPx.toDouble()).put("max", k.maxWidth)
                    .put("color", cssColor(k.color)).put("hint", cssColor(k.hint)),
            )
        }
        web.evaluateJavascript("draw($items)", null)
        val result = withTimeoutOrNull(TIMEOUT_MS) { reply.await() } ?: return false
        withTimeoutOrNull(TIMEOUT_MS) { painted() } ?: return false
        val online = result.getBoolean("katex")
        val boxes = result.getJSONArray("boxes")
        for ((i, key) in batch.withIndex()) {
            val box = boxes.getJSONArray(i)
            val (y, w, h) = List(3) { box.getDouble(it).toFloat() }
            if (y + h > VIEW_DP || w > VIEW_DP) {
                // Passt nicht mehr dazu: nächste Runde. Schon allein zu groß: einzeln anzeigen.
                if (i == 0) MathImages.finish(key, null, keep = false)
                break
            }
            val bitmap = Bitmap.createBitmap((w * density).roundToInt().coerceAtLeast(1), (h * density).roundToInt().coerceAtLeast(1), Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bitmap)
            canvas.translate(0f, -(y * density).roundToInt().toFloat())
            web.draw(canvas)
            MathImages.finish(key, MathImage(bitmap, w, h), keep = online)
            if (i % 4 == 3) yield()
        }
        // Ohne Internet beim ersten Mal fehlt KaTeX: später mit einer frischen Seite noch einmal versuchen.
        if (!online && SystemClock.elapsedRealtime() - born > RETRY_MS) close()
        return true
    }

    private suspend fun painted() {
        val done = CompletableDeferred<Unit>()
        web.postVisualStateCallback(0, object : WebView.VisualStateCallback() {
            override fun onComplete(requestId: Long) { done.complete(Unit) }
        })
        done.await()
    }

    private companion object {
        /** Breite und Höhe der unsichtbaren WebView in dp; breiter wird keine Notiz. */
        const val VIEW_DP = 1600
        const val BATCH = 24
        const val TIMEOUT_MS = 10_000L
        const val RETRY_MS = 30_000L
    }
}

private fun cssColor(c: Int) = String.format("#%06X", c and 0xFFFFFF)

// Aussehen wie der frühere Einzelbrowser: Block mit 1.15em und Abstand, Inline mit 1.05em und Zeilenhöhe 1.2.
// Höhen und Lagen auf ganze Pixel gerundet, damit die Bilder scharf bleiben.
private const val PAGE = """<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
html, body { margin: 0; padding: 0; background: transparent; font-family: sans-serif; overflow: hidden; }
.box { position: absolute; left: 0; white-space: nowrap; }
.inline { line-height: 1.2; }
.inline .katex { font-size: 1.05em; }
.block { display: table; padding: 6px 0; text-align: center; }
.block .katex { font-size: 1.15em; }
.msg, .msg pre { font-size: 13px; text-align: left; white-space: pre-wrap; margin: 4px 0 0; }
</style>$KATEX_HEAD</head><body><script>
function fail(el, it, msg) {
  el.textContent = ""; el.style.width = it.max + "px";
  var m = document.createElement("div"); m.className = "msg"; m.style.color = it.hint; m.textContent = msg; el.appendChild(m);
  if (it.tex.trim()) { var p = document.createElement("pre"); p.textContent = it.tex; m.appendChild(p); }
}
function render(el, it) {
  if (!window.katex) return it.block ? fail(el, it, "Formel braucht einmal Internet zum Laden.") : void (el.textContent = it.tex);
  if (it.block && !it.tex.trim()) return fail(el, it, "Leere Formel");
  try { katex.render(it.tex, el, { displayMode: it.block, throwOnError: false }); }
  catch (e) { if (it.block) fail(el, it, "Formel-Fehler: " + e.message); else el.textContent = it.tex; }
}
function draw(items) {
  document.body.textContent = "";
  var els = items.map(function (it) {
    var el = document.createElement("div");
    el.className = "box " + (it.block ? "block" : "inline");
    el.style.color = it.color; el.style.fontSize = it.px + "px";
    // Nummern (\tag) stehen am rechten Rand der ganzen Zeile.
    if (it.block && /\\tag/.test(it.tex)) el.style.width = it.max + "px";
    document.body.appendChild(el); render(el, it); return el;
  });
  document.body.offsetHeight; // Layout: Erst jetzt fragt die Seite die Schriften an.
  document.fonts.ready.then(function () {
    var y = 0, boxes = els.map(function (el, i) {
      var it = items[i];
      // Zu breite Formeln kleiner setzen: Waagerecht schieben geht nicht.
      if (it.block && el.scrollWidth > it.max) el.style.fontSize = Math.max(9, it.px * it.max / el.scrollWidth * 0.98) + "px";
      el.style.top = y + "px";
      var r = el.getBoundingClientRect(), box = [y, Math.min(Math.ceil(r.width), it.block ? it.max : 1e6), Math.ceil(r.height)];
      y += box[2] + 4;
      return box;
    });
    Impala.drawn(JSON.stringify({ katex: !!window.katex, boxes: boxes }));
  });
}
window.addEventListener("load", function () { Impala.ready(); });
</script></body></html>"""
