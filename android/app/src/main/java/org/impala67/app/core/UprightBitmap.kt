package org.impala67.app.core

import android.graphics.Bitmap
import android.graphics.Matrix
import android.media.ExifInterface
import java.io.InputStream

/**
 * Bild so drehen, wie es aufgenommen wurde. Viele Kameras speichern die Drehung nur als EXIF-Angabe, die
 * `BitmapFactory` nicht beachtet (Browser schon): Hochkant-Fotos lägen sonst auf der Seite. [source] öffnet
 * dieselben Bilddaten noch einmal. Ohne Angabe kommt das Bild unverändert zurück.
 */
fun Bitmap.upright(source: () -> InputStream?): Bitmap {
    val orientation = runCatching {
        source()?.use { ExifInterface(it).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL) }
    }.getOrNull()
    val m = Matrix()
    when (orientation) {
        ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> m.setScale(-1f, 1f)
        ExifInterface.ORIENTATION_ROTATE_180 -> m.setRotate(180f)
        ExifInterface.ORIENTATION_FLIP_VERTICAL -> m.setScale(1f, -1f)
        ExifInterface.ORIENTATION_TRANSPOSE -> { m.setRotate(90f); m.postScale(-1f, 1f) }
        ExifInterface.ORIENTATION_ROTATE_90 -> m.setRotate(90f)
        ExifInterface.ORIENTATION_TRANSVERSE -> { m.setRotate(-90f); m.postScale(-1f, 1f) }
        ExifInterface.ORIENTATION_ROTATE_270 -> m.setRotate(-90f)
        else -> return this
    }
    return Bitmap.createBitmap(this, 0, 0, width, height, m, true)
}
