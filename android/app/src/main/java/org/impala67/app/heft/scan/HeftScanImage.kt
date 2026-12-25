package org.impala67.app.heft.scan

import org.impala67.app.core.upright
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.os.Build
import android.os.ext.SdkExtensions
import java.io.ByteArrayOutputStream
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import org.impala67.app.heft.HeftPage

/** Kante der gespeicherten Scans in Pixeln und JPEG-Qualität wie `SCAN_OUT_MAX_EDGE` / `SCAN_JPEG_QUALITY` (heft-scan-pixels.js). */
const val SCAN_MAX_EDGE = 1800
const val SCAN_JPEG_QUALITY = 78

/** Kante und Qualität gerenderter PDF-Seiten (heft-import.js `PDF_PAGE_MAX_EDGE`, `PDF_JPEG_QUALITY`). */
private const val PDF_MAX_EDGE = 2400
private const val PDF_JPEG_QUALITY = 82

/** Ab so vielen Zeichen gilt eingebetteter PDF-Text als Text der Seite (heft-import.js `importPdf`). */
private const val PDF_TEXT_MIN = 20

/** Eine gescannte Seite als JPEG mit den Maßen in Pixeln; [text]: eingebetteter Text einer PDF-Seite. */
class ScannedPage(val jpeg: ByteArray, val width: Int, val height: Int, val text: String? = null)

/**
 * Liest eine Scan-Datei und skaliert sie wie `fileToImageData` in der PWA. Die Größe wird
 * vorab mit `inSampleSize` verkleinert, damit der Speicher bei großen Fotos reicht.
 * Liefert null, wenn die Datei nicht lesbar ist.
 */
fun decodeScanPage(context: Context, uri: Uri, maxEdge: Int = SCAN_MAX_EDGE): ScannedPage? {
    val resolver = context.contentResolver
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
    val longest = max(bounds.outWidth, bounds.outHeight)
    if (longest <= 0) return null

    var sample = 1
    while (longest / (sample * 2) >= maxEdge) sample *= 2
    val opts = BitmapFactory.Options().apply { inSampleSize = sample }
    val raw = resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, opts) }
        ?.upright { resolver.openInputStream(uri) } ?: return null

    val k = min(1f, maxEdge / max(raw.width, raw.height).toFloat())
    val w = max(1, (raw.width * k).roundToInt())
    val h = max(1, (raw.height * k).roundToInt())
    // Auf Weiß zeichnen wie `fileToImageData`: Transparenz (PNG) würde im JPEG sonst schwarz.
    val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    Canvas(bitmap).apply {
        drawColor(Color.WHITE)
        drawBitmap(raw, null, Rect(0, 0, w, h), Paint(Paint.FILTER_BITMAP_FLAG))
    }
    raw.recycle()
    val result = jpegPage(bitmap)
    bitmap.recycle()
    return result
}

private fun jpegPage(bitmap: Bitmap, quality: Int = SCAN_JPEG_QUALITY, text: String? = null): ScannedPage {
    val out = ByteArrayOutputStream()
    bitmap.compress(Bitmap.CompressFormat.JPEG, quality, out)
    return ScannedPage(out.toByteArray(), bitmap.width, bitmap.height, text)
}

/** Text lesen kann der `PdfRenderer` erst mit der SDK-Erweiterung 13 (Android 15). */
fun pdfTextSupported() =
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && SdkExtensions.getExtensionVersion(Build.VERSION_CODES.S) >= 13

/** Eingebetteter Text wie `cleanOcrText` (scan-ocr.js); `null`, wenn zu wenig da ist – dann liest ihn die Texterkennung. */
@SuppressLint("NewApi")
private fun pageText(page: PdfRenderer.Page): String? {
    if (!pdfTextSupported()) return null
    val raw = runCatching { page.textContents.joinToString("\n") { it.text } }.getOrNull() ?: return null
    return raw.lines().map { it.trim().replace(Regex("\\s+"), " ") }.filter { it.isNotEmpty() }.joinToString("\n")
        .takeIf { it.length >= PDF_TEXT_MIN }
}

/** PDF-Seiten einzeln als JPEG (längste Kante [PDF_MAX_EDGE]) samt Text; es liegt immer nur ein Bitmap im Speicher. */
fun pdfPages(context: Context, uri: Uri): Sequence<ScannedPage> = sequence {
    val fd = context.contentResolver.openFileDescriptor(uri, "r") ?: return@sequence
    fd.use {
        val renderer = runCatching { PdfRenderer(fd) }.getOrNull() ?: return@sequence
        renderer.use {
            for (i in 0 until renderer.pageCount) {
                val page = renderer.openPage(i)
                val k = min(4f, PDF_MAX_EDGE / max(page.width, page.height).toFloat())
                val bmp = Bitmap.createBitmap((page.width * k).roundToInt(), (page.height * k).roundToInt(), Bitmap.Config.ARGB_8888)
                bmp.eraseColor(Color.WHITE)
                page.render(bmp, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                val text = pageText(page)
                page.close()
                val scanned = jpegPage(bmp, PDF_JPEG_QUALITY, text)
                bmp.recycle()
                yield(scanned)
            }
        }
    }
}

/** PDF laut Typ oder Name; manche Dateiverwaltungen melden nur `application/octet-stream` und eine Adresse ohne Endung. */
fun isPdf(context: Context, uri: Uri, name: String?): Boolean =
    context.contentResolver.getType(uri) == "application/pdf" || (name ?: uri.toString()).endsWith(".pdf", ignoreCase = true)

/**
 * Datei für den Heft-Import lesen (heft-import.js `importFilesIntoHeft`): eine PDF wird Seite für
 * Seite, ein Bild ein Blatt (längste Kante 1600). Unlesbares liefert eine leere Liste.
 */
fun importPages(context: Context, uri: Uri, name: String? = null): List<ScannedPage> =
    if (isPdf(context, uri, name)) pdfPages(context, uri).toList()
    else listOfNotNull(decodeScanPage(context, uri, IMPORT_MAX_EDGE))

/** Längste Kante importierter Bilder und Bild-Seiten (heft-import.js `fileToImageData(f, 1600)`). */
const val IMPORT_MAX_EDGE = 1600
