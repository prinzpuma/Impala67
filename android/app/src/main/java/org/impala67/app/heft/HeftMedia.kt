package org.impala67.app.heft

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Paint
import android.graphics.Typeface
import android.util.LruCache
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore
import uniffi.impala_ffi.HeftImage
import uniffi.impala_ffi.HeftText
import kotlin.math.roundToInt

/**
 * Dekodierte Heft-Bilder (Scans, eingefügte Bilder, PDF-Seiten), für alle Hefte gemeinsam und nach
 * Speicher begrenzt. Schlüssel: Inhalts-Hash (bzw. Bild-ID bei Altbildern) und Zielgröße.
 */
private object HeftImageCache : LruCache<String, ImageBitmap>(96 * 1024 * 1024) {
    override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
}

/** Dekodierte Heft-Bilder freigeben (z. B. bei knappem Speicher oder im Hintergrund). */
fun trimHeftImageCache() {
    HeftImageCache.evictAll()
}

/**
 * Bilder einer Heftseite (heft.js `imgEl`), heruntergerechnet auf höchstens [maxSide] Pixel. Fehlende
 * Daten (Fremdgerät hat sie noch nicht geschickt) bleiben weg, bis der Kern ihre Ankunft meldet.
 */
@Composable
fun rememberHeftImages(store: ImpalaStore, pageId: String, heftPageId: String?, images: List<HeftImage>, maxSide: Int): Map<String, ImageBitmap> {
    var loaded by remember(heftPageId) { mutableStateOf(emptyMap<String, ImageBitmap>()) }
    LaunchedEffect(heftPageId, images, maxSide) {
        if (heftPageId == null || images.isEmpty()) {
            loaded = emptyMap()
            return@LaunchedEffect
        }
        // `reads` liest einmal sofort und wieder, sobald Bilddaten nachkommen (die Seite selbst ändert sich dabei nicht).
        store.reads({ c -> images.any { it.blobId in c.heftImages } }) {}
            .collect { loaded = loadHeftImages(store, pageId, heftPageId, images, maxSide, hardware = true) }
    }
    return loaded
}

/**
 * Bilder einer Heftseite dekodieren (für Anzeige und Export); fehlende Daten bleiben weg. [hardware]:
 * direkt in den Grafikspeicher (nur zum Anzeigen: kein Hochladen beim ersten Zeichnen, kein Java-Heap;
 * ein Export, der in eine Software-Bitmap zeichnet, braucht normale Bitmaps).
 */
suspend fun loadHeftImages(store: ImpalaStore, pageId: String, heftPageId: String, images: List<HeftImage>, maxSide: Int, hardware: Boolean = false): Map<String, ImageBitmap> {
    val out = HashMap<String, ImageBitmap>()
    for (im in images) {
        val key = (im.blobId ?: im.id) + "@" + maxSide + if (hardware) "h" else ""
        val bmp = HeftImageCache.get(key) ?: withContext(Dispatchers.IO) {
            val data = runCatching { store.write { it.heftImageData(pageId, heftPageId, im.id) } }.getOrNull()
            data?.bytes?.let { decodeSampled(it, maxSide, hardware) }?.asImageBitmap()?.also { HeftImageCache.put(key, it) }
        }
        if (bmp != null) out[im.id] = bmp
    }
    return out
}

private fun decodeSampled(bytes: ByteArray, maxSide: Int, hardware: Boolean): Bitmap? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    var sample = 1
    while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= maxSide) sample *= 2
    val opts = BitmapFactory.Options().apply {
        inSampleSize = sample
        if (hardware) inPreferredConfig = Bitmap.Config.HARDWARE
    }
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
}

/** Bilder in Seitenkoordinaten (`renderPageTo`: unter den Strichen). */
fun DrawScope.drawHeftImages(images: List<HeftImage>, bitmaps: Map<String, ImageBitmap>, k: Float) {
    for (im in images) {
        val bmp = bitmaps[im.id] ?: continue
        drawImage(
            bmp,
            dstOffset = IntOffset((im.x * k).roundToInt(), (im.y * k).roundToInt()),
            dstSize = IntSize((im.w * k).roundToInt().coerceAtLeast(1), (im.h * k).roundToInt().coerceAtLeast(1)),
        )
    }
}

private const val TEXT_LH = 1.4f
private const val TEXT_PAD = 10f
private val WHITESPACE = Regex("\\s+")
/** Je Thread einer: Export und Ansicht messen und zeichnen gleichzeitig, mit verschiedenen Schriftgrößen. */
private val textPaints = object : ThreadLocal<Paint>() {
    override fun initialValue() = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL) }
}
private val textPaint: Paint get() = textPaints.get()!!
private data class WrapKey(val text: String, val size: Float, val maxW: Float)
private val wrapCache = LruCache<WrapKey, List<String>>(256)

/** Textfelder wie `drawTextBox` (heft.js): Umbruch an Wörtern in Feldbreite, Zeilenhöhe 1,4. */
fun DrawScope.drawHeftTexts(texts: List<HeftText>, k: Float) {
    if (texts.isEmpty()) return
    val textPaint = textPaint
    drawIntoCanvas { canvas ->
        val nc = canvas.nativeCanvas
        nc.save()
        nc.scale(k, k)
        for (t in texts) {
            val size = (t.size ?: 30.0).toFloat()
            textPaint.textSize = size
            textPaint.color = HeftPalette.parse(t.color ?: "#1c1c1e")
            val maxW = maxOf(60f, (t.w ?: 400.0).toFloat() - TEXT_PAD * 2)
            val baseline = -textPaint.fontMetrics.ascent
            wrapLines(t.text, size, maxW).forEachIndexed { i, line ->
                nc.drawText(line, t.x.toFloat() + TEXT_PAD, t.y.toFloat() + TEXT_PAD + i * size * TEXT_LH + baseline, textPaint)
            }
        }
        nc.restore()
    }
}

/** Höhe eines Textfelds in Seiteneinheiten wie `drawTextBox` (`t.h`): Zeilen × Zeilenhöhe + Rand. */
fun heftTextHeight(t: HeftText): Float {
    val size = (t.size ?: 30.0).toFloat()
    val maxW = maxOf(60f, (t.w ?: 400.0).toFloat() - TEXT_PAD * 2)
    return wrapLines(t.text, size, maxW).size * size * TEXT_LH + TEXT_PAD * 2
}

private fun wrapLines(text: String, size: Float, maxW: Float): List<String> {
    val key = WrapKey(text, size, maxW)
    wrapCache.get(key)?.let { return it }
    val textPaint = textPaint
    textPaint.textSize = size
    val lines = ArrayList<String>()
    for (raw in text.split("\n")) {
        var line = ""
        for (word in raw.split(WHITESPACE)) {
            val probe = if (line.isEmpty()) word else "$line $word"
            if (line.isNotEmpty() && textPaint.measureText(probe) > maxW) {
                lines += line
                line = word
            } else {
                line = probe
            }
        }
        lines += line
    }
    wrapCache.put(key, lines)
    return lines
}
