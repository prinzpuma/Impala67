package org.impala67.app.heft

import org.impala67.app.core.rememberQuery
import android.content.Context
import android.content.SharedPreferences
import android.graphics.Bitmap
import android.util.LruCache
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore
import org.impala67.app.ui.theme.Impala
import uniffi.impala_ffi.HeftPageData
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.roundToInt

private const val ThumbWidth = 360

private object HeftThumbnailCache {
    class Entry(val sig: String, val image: ImageBitmap?)

    private val cache = LruCache<String, Entry>(16)

    fun get(key: String, sig: String): Entry? = cache.get(key)?.takeIf { it.sig == sig }

    fun put(key: String, sig: String, image: ImageBitmap?) {
        cache.put(key, Entry(sig, image))
    }

    fun evictAll() {
        cache.evictAll()
    }
}

/** Gibt den globalen Vorschaubild-Cache frei (Aufruf aus `ImpalaApp.onTrimMemory`). */
fun trimHeftThumbnailCache() {
    HeftThumbnailCache.evictAll()
}

/** Ändert sich mit jedem Strich der Seite, auch wenn ein älterer nur verschoben oder umgefärbt wurde. */
private fun thumbSig(data: HeftPageData): String {
    var h = 17L
    for (s in data.strokes) h = (h * 31 + s.id.hashCode()) * 31 + strokeKey(s).hashCode()
    return "${data.id}|${data.height}|${data.strokes.size}|$h"
}

/** Enthält das gerenderte Bild genau die Striche dieser Seite? Nach einer Änderung steht kurz noch das alte da. */
private fun StrokeLayerSnapshot.shows(data: HeftPageData): Boolean =
    drawnKeys.size == data.strokes.size && data.strokes.all { drawnKeys[it.id] == strokeKey(it) }

/**
 * Zuletzt angesehene Heftseite je Heft (in der PWA `HEFT.lastPage`, dort `impala67HeftPos`): Gerätewahl,
 * bleibt über Neustarts erhalten. [init] beim App-Start; davor gilt nur der Speicher der Sitzung.
 */
// funktion: heft.letzte-seite
object HeftLastPage {
    private val pages = ConcurrentHashMap<String, Int>()
    private var prefs: SharedPreferences? = null

    fun init(context: Context) {
        val sp = context.getSharedPreferences("impala67HeftPos", Context.MODE_PRIVATE)
        sp.all.forEach { (id, v) -> if (v is Int) pages[id] = v }
        prefs = sp
    }

    operator fun get(pageId: String) = pages[pageId] ?: 0

    operator fun set(pageId: String, index: Int) {
        if (pages.put(pageId, index) == index) return
        prefs?.edit()?.putInt(pageId, index)?.apply()
    }
}

/**
 * Vorschaubild eines Hefts (Startseite, `.hv-prev.heft`): die zuletzt angesehene Seite, sonst die erste,
 * mit Papier und Strichen. Das Bild füllt die Breite und beginnt oben; was die Höhe nicht fasst, wird abgeschnitten.
 */
@Composable
fun HeftThumbnail(store: ImpalaStore, pageId: String, modifier: Modifier = Modifier) {
    val page by rememberQuery(store, { pageId in it.hefte }, pageId) { core ->
        val ids = core.heftPageIds(pageId)
        ids.getOrNull(HeftLastPage[pageId].coerceIn(0, (ids.size - 1).coerceAtLeast(0)))
            ?.let { runCatching { core.heftPage(pageId, it) }.getOrNull() }
    }
    PageSketch(
        page,
        modifier,
        rememberHeftImages(store, pageId, page?.id, page?.images.orEmpty(), maxSide = ThumbWidth),
        cacheKey = page?.let { "$pageId:${it.id}" },
    )
}

/** Papier, Bilder, Striche und Textfelder einer Seite als Skizze (Startseite und Seitenübersicht). */
@Composable
fun PageSketch(
    data: HeftPageData?,
    modifier: Modifier = Modifier,
    images: Map<String, ImageBitmap> = emptyMap(),
    cacheKey: String? = null,
) {
    val ink = Impala.colors.accent
    val key = cacheKey ?: data?.id
    val sig = remember(data) { data?.let(::thumbSig) }
    val cached = if (key != null && sig != null) HeftThumbnailCache.get(key, sig) else null
    val layer = if (data != null && data.strokes.isNotEmpty() && cached == null) {
        val cache = remember(key) { StrokeCache() }
        rememberStrokeLayer(data.strokes, cache, targetWidth = ThumbWidth, pageH = data.height.toFloat())
    } else {
        null
    }
    val strokeImage = cached?.image ?: layer?.image
    LaunchedEffect(key, sig, layer) {
        val img = layer?.image
        if (data != null && key != null && sig != null && img != null && layer.shows(data) && HeftThumbnailCache.get(key, sig) == null) {
            // Eigene unveränderliche Kopie: PageStrokeLayer nutzt wiederverwendbare Puffer.
            val copy = withContext(Dispatchers.Default) {
                runCatching { img.asAndroidBitmap().copy(Bitmap.Config.ARGB_8888, false)?.apply { prepareToDraw() }?.asImageBitmap() }.getOrNull()
            }
            if (copy != null) HeftThumbnailCache.put(key, sig, copy)
        }
    }

    Canvas(modifier) {
        val k = size.width / HeftPage.WIDTH
        drawPaper(Paper.of(data?.paper.orEmpty()), ink, k, data?.height?.toFloat() ?: HeftPage.HEIGHT)
        drawHeftImages(data?.images.orEmpty(), images, k)
        strokeImage?.let {
            drawImage(
                image = it,
                dstSize = IntSize(size.width.roundToInt(), size.height.roundToInt()),
                filterQuality = FilterQuality.Low,
            )
        }
        drawHeftTexts(data?.texts.orEmpty(), k)
    }
}
