package org.impala67.app.editor

import android.content.Context
import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.webkit.MimeTypeMap
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.firstOrNull
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore
import uniffi.impala_ffi.MediaInfo
import uniffi.impala_ffi.safeFileName

/** Höchstens so viel Platz belegen Kopien von Mediendateien im Cache; die am längsten unbenutzten gehen zuerst. */
private const val MAX_CACHE = 512L * 1024 * 1024

/** Datei-Id eines Blocks, wie sie der Sync meldet (Altformat `blob:<uuid>` liegt unter der bloßen UUID). */
private fun storedId(src: String) = src.removePrefix("blob:")

/** Typ und Größe eines Dateiblocks; wartet, bis der Sync die Datei gebracht hat. */
internal suspend fun ImpalaStore.awaitMediaInfo(src: String, name: String): MediaInfo? =
    reads({ storedId(src) in it.files }) { it.mediaInfo(src, name) }.firstOrNull { it != null }

/**
 * Gespeicherte Datei als Datei im Cache, für den Player und andere Apps. Der Kern schreibt sie selbst: Ein langes
 * Video läuft so nie durch den Java-Speicher. `null`, solange es sie nicht gibt.
 */
internal suspend fun cachedFile(context: Context, store: ImpalaStore, id: String, info: MediaInfo, name: String): File? =
    withContext(Dispatchers.IO) {
        val root = File(context.cacheDir, "files")
        // Ordner je Datei: Zwei Dateien mit gleichem Namen überschrieben sich sonst.
        val dir = File(root, safeFileName(id, "datei")).apply { mkdirs() }
        val file = File(dir, safeFileName(name.ifBlank { "Datei" + extensionOf(info.mime) }, "Datei"))
        if (file.length() != info.size.toLong() || !file.exists()) {
            if (!store.core.copyFile(id, file.path)) return@withContext null
        }
        dir.setLastModified(System.currentTimeMillis())
        trim(root, keep = dir)
        file
    }

private fun extensionOf(mime: String) = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime)?.let { ".$it" }.orEmpty()

private fun trim(root: File, keep: File) {
    val dirs = root.listFiles().orEmpty().sortedByDescending { if (it == keep) Long.MAX_VALUE else it.lastModified() }
    var used = 0L
    for (dir in dirs) {
        used += dir.walkTopDown().filter { it.isFile }.sumOf { it.length() }
        if (used > MAX_CACHE && dir != keep) dir.deleteRecursively()
    }
}

/** Abspielbare Quelle: Datei im Cache oder Web-Adresse. [poster] ist das erste Bild eines Videos. */
internal class PlayableMedia(val uri: Uri, val durationMs: Long, val aspect: Float, val poster: Bitmap?)

/** Bereitet einen Block zum Abspielen vor; `null`, wenn die Quelle nicht abspielbar ist. */
internal suspend fun loadPlayable(context: Context, store: ImpalaStore, info: MediaInfo, src: String, name: String): PlayableMedia? {
    val id = info.fileId ?: return Uri.parse(src).takeIf { isWebAddress(src) }?.let { PlayableMedia(it, 0, 0f, null) }
    val file = cachedFile(context, store, id, info, name) ?: return null
    return withContext(Dispatchers.IO) { describe(file, info.mime.startsWith("video/")) }
}

internal fun isWebAddress(src: String) = src.startsWith("https://", ignoreCase = true) || src.startsWith("http://", ignoreCase = true)

private fun describe(file: File, video: Boolean): PlayableMedia {
    val uri = Uri.fromFile(file)
    val meta = MediaMetadataRetriever()
    // Kennt Android das Format nicht, bleibt die Vorschau leer; der Player meldet es dann selbst.
    return try {
        meta.setDataSource(file.path)
        fun number(key: Int) = meta.extractMetadata(key)?.toLongOrNull() ?: 0
        val frame = if (video) meta.getFrameAtTime(0)?.let(::previewSize) else null
        val aspect = if (frame != null) frame.width.toFloat() / frame.height else 0f
        PlayableMedia(uri, number(MediaMetadataRetriever.METADATA_KEY_DURATION), aspect, frame)
    } catch (_: RuntimeException) {
        PlayableMedia(uri, 0, 0f, null)
    } finally {
        runCatching { meta.release() }
    }
}

/** Ein 4K-Standbild belegte sonst über 30 MB je Block. */
private fun previewSize(frame: Bitmap): Bitmap {
    val k = 1280f / maxOf(frame.width, frame.height)
    if (k >= 1f) return frame
    return Bitmap.createScaledBitmap(frame, (frame.width * k).toInt().coerceAtLeast(1), (frame.height * k).toInt().coerceAtLeast(1), true)
        .also { if (it !== frame) frame.recycle() }
}
