package org.impala67.app.editor

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color as AndroidColor
import android.view.MotionEvent
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.delay
import org.impala67.app.ui.theme.Impala
import org.json.JSONObject
import uniffi.impala_ffi.svgSource

/** Was die WebView zeichnet: Formelblock (KaTeX), Inline-Formel, Mermaid-Diagramm oder SVG-Grafik (web/diagram.js). */
internal enum class RichKind { Math, InlineMath, Mermaid, Svg }

/** Diagramm-Sprache eines Codeblocks (`diagramLang` in diagram.js), sonst `null`. */
internal fun diagramKind(language: String): RichKind? = when (language.trim().lowercase()) {
    "mermaid" -> RichKind.Mermaid
    "svg" -> RichKind.Svg
    else -> null
}

// Gleiche Versionen und Prüfsummen wie die PWA (web/optional-modules.js); die WebView hält sie im Cache.
private const val KATEX_CSS = "https://cdn.jsdelivr.net/npm/katex@0.19.0/dist/katex.min.css"
private const val KATEX_CSS_SRI = "sha384-3rdsX6e5mueWyoweR9NIVmtEsUkokpBT/0ALqKKIBMr9j4qhHkaIkAcGgsE6uVlp"
private const val KATEX_JS = "https://cdn.jsdelivr.net/npm/katex@0.19.0/dist/katex.min.js"
private const val KATEX_JS_SRI = "sha384-QFFtAGzvvj+bfgCGxXJlNZZR1nXEZgvG8tDLCCY1F19xl20WlfTYgguB4VcNdxYk"
private const val MERMAID_JS = "https://cdn.jsdelivr.net/npm/mermaid@11.17.2/dist/mermaid.min.js"
private const val MERMAID_JS_SRI = "sha384-EOXBFmc3gx5mb+vn0vPvvGqACToJD24hhacX5Yx+8NUUQrHIle/Qi5Bg9o3zKwW2"

/** Kopfzeilen, die KaTeX bzw. Mermaid laden (auch für die Druckansicht). */
internal const val KATEX_HEAD = """<link rel="stylesheet" href="$KATEX_CSS" integrity="$KATEX_CSS_SRI" crossorigin="anonymous">
<script src="$KATEX_JS" integrity="$KATEX_JS_SRI" crossorigin="anonymous"></script>"""
internal const val MERMAID_HEAD = """<script src="$MERMAID_JS" integrity="$MERMAID_JS_SRI" crossorigin="anonymous"></script>"""

/** Schriftgröße der Formeln neben Notiztext (CSS-Pixel; die WebView rechnet die Systemschriftgröße selbst ein). */
internal const val MATH_PX = 16f

/**
 * Formel, Mermaid oder SVG als Grafik. Sie nimmt keine Berührungen an, damit ein Tipp wie bei
 * jedem Block die Bearbeitung öffnet. [debounceMs] verzögert das Neuzeichnen beim Tippen (Live-Vorschau).
 */
@Composable
internal fun RichBlock(kind: RichKind, source: String, modifier: Modifier = Modifier, debounceMs: Long = 0, fontPx: Float = MATH_PX) {
    if (kind == RichKind.Math) MathBlock(source, modifier, debounceMs, fontPx) else WebBlock(kind, source, modifier, debounceMs, fontPx)
}

/** Eigene WebView für Diagramme und SVG (und für Formeln, die [MathImages] nicht als Bild setzen kann). */
@Composable
private fun WebBlock(kind: RichKind, source: String, modifier: Modifier, debounceMs: Long, fontPx: Float) {
    val c = Impala.colors
    val shown by produceState(source, source) { if (debounceMs > 0) delay(debounceMs); value = source }
    val html = remember(kind, shown, fontPx, c.text, c.text2, c.isDark) { richHtml(kind, shown, fontPx, c.text, c.text2, c.isDark) }
    var heightDp by remember { mutableFloatStateOf(if (kind == RichKind.Math) 56f else 120f) }
    AndroidView(
        factory = { ctx -> PassiveWebView(ctx) { _, h -> heightDp = h } },
        update = { it.show(html) },
        onRelease = { it.destroy() },
        modifier = modifier.fillMaxWidth().height(heightDp.dp),
    )
}

/** Fertiges Bild der Formel; `null`, solange es entsteht. [failed]: geht nur als einzelne WebView. */
@Composable
private fun rememberMath(key: MathKey?, failed: () -> Unit): MathImage? {
    val activity = LocalActivity.current
    val loaded by produceState<MathImage?>(null, key) {
        if (key == null || MathImages.peek(key) != null) return@produceState
        val image = activity?.let { MathImages.load(it, key) }
        if (image == null) failed() else value = image
    }
    return key?.let(MathImages::peek) ?: loaded
}

/** Breite (dp) des zuletzt gezeigten Formelblocks: So passt das Bild beim Scrollen schon im ersten Durchgang. */
private var lastMathWidth = 0

/** Formelblock `$$…$$`; beim Tippen bleibt das alte Bild stehen, bis das neue fertig ist. */
@Composable
private fun MathBlock(source: String, modifier: Modifier, debounceMs: Long, fontPx: Float) {
    val c = Impala.colors
    val density = LocalDensity.current
    val shown by produceState(source, source) { if (debounceMs > 0) delay(debounceMs); value = source }
    var width by remember { mutableIntStateOf(lastMathWidth) }
    var failed by remember(shown) { mutableStateOf(false) }
    if (failed) {
        WebBlock(RichKind.Math, shown, modifier, 0, fontPx)
        return
    }
    val key = if (width == 0) null else MathKey(shown, true, fontPx, c.text.toArgb(), c.text2.toArgb(), width, density.density, density.fontScale)
    val math = rememberMath(key) { failed = true }
    Box(
        modifier.fillMaxWidth()
            .onSizeChanged { width = (it.width / density.density).toInt(); lastMathWidth = width }
            .heightIn(min = if (math == null) 56.dp else 0.dp),
        contentAlignment = Alignment.Center,
    ) {
        if (math != null) Image(math.image, shown, Modifier.size(math.width.dp, math.height.dp), contentScale = ContentScale.FillBounds)
    }
}

/** Inline-Formel `$…$` im Fließtext; meldet ihre Größe (dp), damit der Platzhalter im Text passt. */
@Composable
internal fun InlineMathView(source: String, fontPx: Int, onSize: (Float, Float) -> Unit, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val density = LocalDensity.current
    var failed by remember { mutableStateOf(false) }
    if (failed) {
        val html = remember(source, fontPx, c.text, c.text2, c.isDark) { richHtml(RichKind.InlineMath, source, fontPx.toFloat(), c.text, c.text2, c.isDark) }
        AndroidView(
            factory = { ctx -> PassiveWebView(ctx, onSize) },
            update = { it.show(html) },
            onRelease = { it.destroy() },
            modifier = modifier,
        )
        return
    }
    val key = MathKey(source, false, fontPx.toFloat(), c.text.toArgb(), c.text2.toArgb(), 0, density.density, density.fontScale)
    val math = rememberMath(key) { failed = true } ?: return
    LaunchedEffect(math) { onSize(math.width, math.height) }
    Image(math.image, source, modifier, alignment = Alignment.TopStart, contentScale = ContentScale.None)
}

/** WebView ohne Navigation, Datei- und Inhaltszugriff; meldet ihre Größe über `Impala.size`. */
@SuppressLint("SetJavaScriptEnabled", "ViewConstructor")
private class PassiveWebView(context: Context, onSize: (Float, Float) -> Unit) : WebView(context) {
    private var loaded: String? = null

    init {
        setBackgroundColor(AndroidColor.TRANSPARENT)
        isVerticalScrollBarEnabled = false
        isHorizontalScrollBarEnabled = false
        settings.javaScriptEnabled = true
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        settings.domStorageEnabled = false
        settings.cacheMode = WebSettings.LOAD_CACHE_ELSE_NETWORK
        webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true
        }
        // Die Seite meldet nur ihre Größe (CSS-Pixel = dp bei `width=device-width`).
        addJavascriptInterface(object {
            @JavascriptInterface
            fun size(w: Float, h: Float) { post { if (h > 0) onSize(w, h) } }
        }, "Impala")
    }

    fun show(html: String) {
        if (html == loaded) return
        loaded = html
        loadDataWithBaseURL("https://impala67.invalid/", html, "text/html", "utf-8", null)
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun dispatchTouchEvent(event: MotionEvent?) = false
}

// Zu breite Formeln kleiner setzen: Die WebView nimmt keine Berührungen an, waagerecht schieben geht nicht.
private const val FIT_WIDTH = """
  out.style.fontSize = "";
  if (out.scrollWidth > out.clientWidth && out.clientWidth > 0) {
    var px = parseFloat(getComputedStyle(out).fontSize);
    out.style.fontSize = Math.max(9, px * out.clientWidth / out.scrollWidth * 0.98) + "px";
  }
"""

private fun css(c: Color) = String.format("#%06X", c.toArgb() and 0xFFFFFF)

private fun richHtml(kind: RichKind, source: String, fontPx: Float, text: Color, text2: Color, dark: Boolean): String {
    val src = JSONObject.quote(source) // maskiert auch „</“, das Skript kann nicht vorzeitig enden
    val head = when (kind) {
        RichKind.Math, RichKind.InlineMath -> KATEX_HEAD
        RichKind.Mermaid -> MERMAID_HEAD
        RichKind.Svg -> ""
    }
    val render = when (kind) {
        RichKind.Math -> """
if (!window.katex) return fail("Formel braucht einmal Internet zum Laden.");
if (!SRC.trim()) return fail("Leere Formel");
try { katex.render(SRC, out, { displayMode: true, throwOnError: false }); done(); }
catch (e) { fail("Formel-Fehler: " + e.message); }"""
        RichKind.InlineMath -> """
if (!window.katex) { out.textContent = SRC; return done(); }
try { katex.render(SRC, out, { displayMode: false, throwOnError: false }); } catch (e) { out.textContent = SRC; }
done();"""
        RichKind.Mermaid -> """
if (!SRC.trim()) return fail("Leeres Diagramm");
if (!window.mermaid) return fail("Diagramm braucht einmal Internet zum Laden.");
mermaid.initialize({ startOnLoad: false, theme: ${if (dark) "\"dark\"" else "\"default\""}, securityLevel: "strict", suppressErrorRendering: true });
mermaid.render("d" + Date.now(), SRC).then(function (r) { out.innerHTML = r.svg; done(); })
  .catch(function (e) { fail("Diagramm-Fehler: " + (e && e.message || e)); });"""
        // Als Bild eingebunden: Skripte und Nachladen im SVG sind damit wirkungslos (statt DOMPurify). Prüfen und
        // reparieren (nacktes `<`, fehlendes xmlns) macht der Kern; bei Fehlern zeigt `fail` die unveränderte Quelle.
        RichKind.Svg -> """
var s = ${JSONObject.quote(svgSource(source).orEmpty())};
if (!s) return fail("Kein gültiges SVG");
var img = new Image(); img.onload = done; img.onerror = function () { fail("Kein gültiges SVG"); };
img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(s); out.appendChild(img);"""
    }
    val outCss = if (kind == RichKind.InlineMath) {
        "#out { display: inline-block; white-space: nowrap; font-size: ${fontPx}px; line-height: 1.2; }\n.katex { font-size: 1.05em; }"
    } else {
        "#out { padding: 6px 0; text-align: center; overflow-x: auto; font-size: ${fontPx}px; }\n.katex { font-size: 1.15em; }"
    }
    return """<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
html, body { margin: 0; padding: 0; background: transparent; color: ${css(text)}; font-family: sans-serif; overflow: hidden; }
$outCss
#out svg, #out img { max-width: 100%; height: auto; }
.msg { font-size: 13px; color: ${css(text2)}; text-align: left; }
pre { white-space: pre-wrap; text-align: left; font-size: 13px; margin: 4px 0 0; }
</style>$head</head><body><div id="out"></div><script>
var SRC = $src, out = document.getElementById("out");
function done() {
${if (kind == RichKind.Math) FIT_WIDTH else ""}  var r = out.getBoundingClientRect();
  // Blockinhalt: Unterkante von #out (overflow → eigener Formatierungskontext, Ränder inklusive).
  // scrollHeight des Dokuments wuchs mit der WebView mit und schrumpfte nie wieder.
  Impala.size(Math.ceil(r.width), Math.ceil(${if (kind == RichKind.InlineMath) "r.height" else "r.bottom"}));
}
function fail(msg) {
  out.textContent = "";
  var m = document.createElement("div"); m.className = "msg"; m.textContent = msg; out.appendChild(m);
  if (SRC.trim()) { var p = document.createElement("pre"); p.textContent = SRC; out.appendChild(p); }
  done();
}
new ResizeObserver(done).observe(document.body);
// KaTeX-Schriften kommen oft nach dem ersten Messen und machen die Formel breiter, ohne dass body wächst.
document.fonts.addEventListener("loadingdone", done);
window.addEventListener("load", function () {$render
});
</script></body></html>"""
}
