package org.impala67.app.settings

import android.content.ClipData
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.unit.dp
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.LuminanceSource
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import com.google.zxing.qrcode.QRCodeWriter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import org.impala67.app.ui.theme.Space
import uniffi.impala_ffi.syncPairingLink
import kotlin.coroutines.resume
import kotlin.math.max

private const val MAX_QR_EDGE = 1600

/** Ergebnis beim Lesen eines QR-Codes aus einem Foto oder Screenshot. */
internal sealed interface QrDecodeResult {
    data class Found(val text: String) : QrDecodeResult
    data object NotFound : QrDecodeResult
    data object Unreadable : QrDecodeResult
}

/** Googles Code-Scanner (eigenes Fenster, keine Kamera-Berechtigung). `null`: abgebrochen/fehlgeschlagen. */
suspend fun scanQrCode(context: Context): String? = suspendCancellableCoroutine { cont ->
    val options = GmsBarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).build()
    GmsBarcodeScanning.getClient(context, options).startScan()
        .addOnSuccessListener { cont.resume(it.rawValue) }
        .addOnCanceledListener { cont.resume(null) }
        .addOnFailureListener { cont.resume(null) }
}

/** Liest einen QR-Code aus einem Bild-URI (Foto oder Screenshot) im Hintergrund per ZXing. */
suspend fun decodeQrFromUri(context: Context, uri: Uri): String? =
    (decodeQrImport(context, uri) as? QrDecodeResult.Found)?.text

internal suspend fun decodeQrImport(context: Context, uri: Uri): QrDecodeResult = withContext(Dispatchers.IO) {
    val resolver = context.contentResolver
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    try {
        val stream = resolver.openInputStream(uri) ?: return@withContext QrDecodeResult.Unreadable
        stream.use { BitmapFactory.decodeStream(it, null, bounds) }
    } catch (_: Exception) {
        return@withContext QrDecodeResult.Unreadable
    }
    val longest = max(bounds.outWidth, bounds.outHeight)
    if (longest <= 0) return@withContext QrDecodeResult.Unreadable

    var sample = 1
    while (longest / sample > MAX_QR_EDGE && sample < Int.MAX_VALUE / 2) sample *= 2
    val opts = BitmapFactory.Options().apply {
        inSampleSize = sample
        inPreferredConfig = Bitmap.Config.ARGB_8888
    }
    val bitmap = try {
        resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, opts) }
    } catch (_: Exception) {
        null
    } ?: return@withContext QrDecodeResult.Unreadable

    try {
        val w = bitmap.width
        val h = bitmap.height
        if (w <= 0 || h <= 0) return@withContext QrDecodeResult.Unreadable
        val pixels = IntArray(w * h)
        bitmap.getPixels(pixels, 0, w, 0, 0, w, h)
        val source = RGBLuminanceSource(w, h, pixels)
        val hints = mapOf(
            DecodeHintType.TRY_HARDER to true,
            DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
        )
        val reader = QRCodeReader()
        val text = decodeQrWithReader(reader, source, hints)
            ?: decodeQrWithReader(reader, source.invert(), hints)
        if (text.isNullOrBlank()) QrDecodeResult.NotFound else QrDecodeResult.Found(text)
    } finally {
        bitmap.recycle()
    }
}

private fun decodeQrWithReader(
    reader: QRCodeReader,
    source: LuminanceSource,
    hints: Map<DecodeHintType, Any>,
): String? = try {
    reader.decode(BinaryBitmap(HybridBinarizer(source)), hints).text
} catch (_: ReaderException) {
    null
} finally {
    reader.reset()
}

/** „Gerät automatisch koppeln“: QR-Code mit dem Kopplungs-Link und „Kopplungs-Link kopieren“. */
@Composable
fun CfPairingDialog(url: String, key: String, toast: (String) -> Unit, onDismiss: () -> Unit) {
    val link = remember(url, key) { syncPairingLink(url, key) }
    val qr = remember(link) { qrBitmap(link, 640).asImageBitmap() }
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Gerät automatisch koppeln") },
        text = {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(
                    "Scanne den QR-Code mit Impala67 auf dem anderen Gerät (Einstellungen → Sync & Backup → QR-Code scannen).",
                )
                Box(Modifier.padding(top = Space.s4).background(Color.White).padding(Space.s3)) {
                    Image(qr, contentDescription = "Kopplungs-QR-Code", filterQuality = FilterQuality.None, modifier = Modifier.size(220.dp))
                }
            }
        },
        confirmButton = {
            TextButton(onClick = {
                scope.launch {
                    clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("Kopplungs-Link", link)))
                    toast("Kopplungs-Link kopiert – schick ihn an dein anderes Gerät (z. B. per Notiz oder Mail).")
                }
            }) { Text("Kopplungs-Link kopieren") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Schließen") } },
        modifier = Modifier.fillMaxWidth(),
    )
}

private fun qrBitmap(text: String, size: Int): Bitmap {
    val matrix = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, size, size)
    val pixels = IntArray(size * size) { i -> if (matrix.get(i % size, i / size)) 0xFF000000.toInt() else 0xFFFFFFFF.toInt() }
    return Bitmap.createBitmap(pixels, size, size, Bitmap.Config.ARGB_8888)
}
