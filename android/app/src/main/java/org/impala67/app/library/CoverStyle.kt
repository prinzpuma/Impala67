package org.impala67.app.library

import org.impala67.app.core.upright
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.LruCache
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore
import org.impala67.app.notes.pageTitle
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.PageSummary
import java.io.ByteArrayOutputStream
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/** Individuelles Heft-Cover aus der ID (`coverLook` in `web/library.js`, FNV-1a 32-bit unsigned). */
class CoverLook(p: PageSummary) {
    val top: Color
    val bottom: Color
    val pattern: Int
    val band: Boolean

    init {
        val s = p.id.ifEmpty { p.title }
        var h = 2166136261u
        for (ch in s) h = (h xor ch.code.toUInt()) * 16777619u
        val preset = p.cover.takeIf { it.isNotEmpty() }
        val hue: Int
        val sat: Int
        val light: Int
        if (preset == "mono") {
            hue = 220
            sat = 6
            light = 22 + ((h shr 10) % 8u).toInt()
        } else {
            val base = HUES[preset]
            hue = if (base != null) base + (h % 29u).toInt() - 14 else ((h * 47u) % 360u).toInt()
            sat = 20 + ((h shr 6) % 14u).toInt()
            light = 28 + ((h shr 10) % 10u).toInt()
        }
        top = hslToColor(hue.toFloat(), sat / 100f, ((light + 5) / 100f).coerceIn(0f, 1f))
        bottom = hslToColor(hue.toFloat(), sat / 100f, ((light - 6) / 100f).coerceIn(0f, 1f))
        pattern = ((h shr 14) % 5u).toInt()
        band = ((h shr 21) % 3u) == 0u
    }

    private companion object {
        val HUES = mapOf("sunset" to 18, "ocean" to 214, "forest" to 148, "grape" to 282)
    }
}

fun hslToColor(h: Float, s: Float, l: Float): Color {
    val c = (1f - abs(2f * l - 1f)) * s
    val hp = ((h % 360f) + 360f) % 360f / 60f
    val x = c * (1f - abs(hp % 2f - 1f))
    val (r, g, b) = when (hp.toInt()) {
        0 -> Triple(c, x, 0f); 1 -> Triple(x, c, 0f); 2 -> Triple(0f, c, x)
        3 -> Triple(0f, x, c); 4 -> Triple(x, 0f, c); else -> Triple(c, 0f, x)
    }
    val m = l - c / 2f
    return Color((r + m).coerceIn(0f, 1f), (g + m).coerceIn(0f, 1f), (b + m).coerceIn(0f, 1f))
}

private object CoverImageCache : LruCache<String, ImageBitmap>(48)

/** Lädt ein Cover-Bild (`coverImg`) aus dem Kern, skaliert auf max. 640 px und cached es. */
@Composable
fun CoverImage(store: ImpalaStore, id: String, modifier: Modifier = Modifier) {
    var bmp by remember(id) { mutableStateOf(CoverImageCache.get(id)) }
    LaunchedEffect(id) {
        if (bmp != null) return@LaunchedEffect
        store.awaitFile(id) { bytes ->
            decodeCoverBitmap(bytes, 640)?.asImageBitmap()?.also { CoverImageCache.put(id, it) }
        }?.let { bmp = it }
    }
    bmp?.let { Image(it, null, modifier, contentScale = ContentScale.Crop) }
}

private fun decodeCoverBitmap(bytes: ByteArray, maxSide: Int): Bitmap? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    var sample = 1
    while (max(bounds.outWidth, bounds.outHeight) / sample > maxSide * 2) sample *= 2
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })?.upright { bytes.inputStream() }
}

/**
 * Verkleinert ein gewähltes Bild auf max. 1600 px und kodiert es als JPEG (85 %). `null`, wenn es nicht lesbar ist:
 * Cloud-Fotos ohne Netz werfen beim Öffnen, das beendete sonst die App.
 */
suspend fun encodeCoverJpeg(context: Context, uri: Uri): ByteArray? = withContext(Dispatchers.IO) {
    val raw = runCatching { context.contentResolver.openInputStream(uri)?.use { it.readBytes() } }.getOrNull() ?: return@withContext null
    val bmp = decodeCoverBitmap(raw, 1600) ?: return@withContext null
    val scale = min(1f, 1600f / max(bmp.width, bmp.height).coerceAtLeast(1))
    val outBmp = if (scale < 1f) Bitmap.createScaledBitmap(bmp, max(1, (bmp.width * scale).toInt()), max(1, (bmp.height * scale).toInt()), true) else bmp
    // Durchsichtige Bilder (PNG) auf Weiß: JPEG machte die Flächen sonst schwarz.
    val opaque = if (!outBmp.hasAlpha()) outBmp else Bitmap.createBitmap(outBmp.width, outBmp.height, Bitmap.Config.ARGB_8888).also {
        android.graphics.Canvas(it).apply { drawColor(android.graphics.Color.WHITE); drawBitmap(outBmp, 0f, 0f, null) }
    }
    ByteArrayOutputStream().use { out -> opaque.compress(Bitmap.CompressFormat.JPEG, 85, out); out.toByteArray() }
}

/** Modernes GoodNotes-6-Cover: matter Farbton, dezentes Muster, feiner Buchfalz, ruhige Banderole oder randloses Foto. */
@Composable
fun NotebookCover(store: ImpalaStore, page: PageSummary, height: Dp = 244.dp, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val look = remember(page.id, page.title, page.cover) { CoverLook(page) }
    val shape = RoundedCornerShape(topStart = 5.dp, topEnd = 14.dp, bottomEnd = 14.dp, bottomStart = 5.dp)
    val shadowColor = if (c.isDark) Color.Black.copy(alpha = 0.46f) else Color(0xFF282014).copy(alpha = 0.22f)
    val edgeColor = if (c.isDark) Color.White.copy(alpha = 0.10f) else Color.Black.copy(alpha = 0.08f)

    BoxWithConstraints(
        modifier
            .height(height)
            .shadow(if (c.isDark) 10.dp else 8.dp, shape, ambientColor = shadowColor, spotColor = shadowColor)
            .clip(shape)
            .background(if (page.coverImg != null) c.surface else look.bottom)
            .border(1.dp, edgeColor, shape),
    ) {
        val img = page.coverImg
        if (img != null) {
            CoverImage(store, img, Modifier.fillMaxSize())
            Box(
                Modifier.fillMaxSize().background(
                    Brush.linearGradient(
                        0f to Color.White.copy(alpha = 0.12f),
                        0.42f to Color.Transparent,
                        1f to Color.Black.copy(alpha = 0.12f),
                    ),
                ),
            )
        } else {
            CoverBackdrop(look)
            if (look.band) {
                Row(Modifier.align(Alignment.TopEnd).padding(end = maxWidth * 0.11f).fillMaxHeight()) {
                    Box(
                        Modifier.width(7.dp).fillMaxHeight().background(
                            Brush.horizontalGradient(listOf(Color.Black.copy(alpha = 0.26f), Color.Black.copy(alpha = 0.16f))),
                        ),
                    )
                    Box(Modifier.width(1.dp).fillMaxHeight().background(Color.White.copy(alpha = 0.07f)))
                }
            }
            Box(
                Modifier.fillMaxSize().padding(start = 10.dp)
                    .padding(horizontal = maxWidth * 0.12f, vertical = maxHeight * 0.18f),
                contentAlignment = Alignment.Center,
            ) {
                CoverBanderole(pageTitle(page))
            }
        }
        // Farbiger Buchfalz als lichtdurchlässiges Overlay (15 dp, GoodNotes-6-Stil)
        Box(
            Modifier.align(Alignment.CenterStart).width(15.dp).fillMaxHeight().background(
                Brush.horizontalGradient(
                    0f to Color.Black.copy(alpha = 0.28f),
                    0.56f to Color.Black.copy(alpha = 0.10f),
                    0.72f to Color.Black.copy(alpha = 0.28f),
                    0.82f to Color.White.copy(alpha = 0.18f),
                    1f to Color.Transparent,
                ),
            ),
        )
        // Feiner oberer Lichtglanz auf dem Einband
        Box(Modifier.align(Alignment.TopCenter).fillMaxWidth().height(1.dp).background(Color.White.copy(alpha = 0.16f)))
    }
}

@Composable
private fun CoverBackdrop(look: CoverLook) {
    Canvas(Modifier.fillMaxSize()) {
        val w = size.width
        val h = size.height
        // 155°-Verlauf von look.top nach look.bottom
        drawRect(
            brush = Brush.linearGradient(
                colors = listOf(look.top, look.bottom),
                start = Offset(w * 0.29f, 0f),
                end = Offset(w * 0.71f, h),
            ),
        )
        when (look.pattern) {
            0 -> drawRect(
                brush = Brush.verticalGradient(
                    0f to Color.White.copy(alpha = 0.05f),
                    0.40f to Color.Transparent,
                    1f to Color.Black.copy(alpha = 0.08f),
                ),
            )
            1 -> {
                val step = 16.dp.toPx()
                val r = 1.1.dp.toPx()
                val dot = Color.White.copy(alpha = 0.09f)
                var y = step / 2f
                while (y < h) {
                    var x = step / 2f
                    while (x < w) {
                        drawCircle(dot, r, Offset(x, y))
                        x += step
                    }
                    y += step
                }
            }
            2 -> {
                val step = 16.dp.toPx()
                val stroke = 1.dp.toPx()
                val line = Color.White.copy(alpha = 0.055f)
                var x = step
                while (x < w) {
                    drawRect(line, Offset(x, 0f), Size(stroke, h))
                    x += step
                }
                var y = step
                while (y < h) {
                    drawRect(line, Offset(0f, y), Size(w, stroke))
                    y += step
                }
            }
            3 -> drawRect(Color.Black.copy(alpha = 0.14f), Offset(0f, h * 0.74f), Size(w, h * 0.10f))
            4 -> drawCircle(Color.White.copy(alpha = 0.09f), max(w, h) * 0.42f, Offset(w * 0.85f, h * 0.90f))
        }
    }
}

@Composable
private fun CoverBanderole(title: String) {
    val isDark = Impala.colors.isDark
    val short = title.trim().ifEmpty { "Ohne Titel" }.let { if (it.length > 34) it.take(34) + "…" else it }
    val bg = if (isDark) Color(236, 233, 226).copy(alpha = 0.90f) else Color.White.copy(alpha = 0.92f)
    val shape = RoundedCornerShape(Radius.sm)
    Box(
        Modifier
            .fillMaxWidth()
            .shadow(4.dp, shape, ambientColor = Color.Black.copy(alpha = 0.18f), spotColor = Color.Black.copy(alpha = 0.18f))
            .clip(shape)
            .background(bg)
            .border(1.dp, Color.White.copy(alpha = 0.50f), shape)
            .padding(12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            short,
            color = Color(0xFF1D1F24),
            fontSize = TextSize.xs,
            fontWeight = FontWeight.SemiBold,
            lineHeight = 15.6.sp,
            letterSpacing = (-0.005).em,
            textAlign = TextAlign.Center,
            maxLines = 3,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
