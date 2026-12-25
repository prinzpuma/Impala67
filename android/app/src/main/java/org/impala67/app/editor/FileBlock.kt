package org.impala67.app.editor

import android.content.Context
import android.widget.Toast
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import uniffi.impala_ffi.MdBlockKind
import uniffi.impala_ffi.MediaInfo

/** Was ein Dateiblock zeigt, sobald Typ und Datei bekannt sind. */
private sealed interface FileView {
    data object Loading : FileView
    data object Other : FileView
    data object Picture : FileView
    class Video(val media: PlayableMedia) : FileView
    class Audio(val media: PlayableMedia) : FileView
}

/**
 * Datei oder Medium (`hydrateFileBlock` in web/editor.js): Video und Audio spielen in der Seite, Bilder werden
 * gezeigt, alles andere öffnet eine App des Geräts. Bis die Datei da ist, steht nur ihr Name.
 */
@Composable
internal fun FileBlock(key: String, k: MdBlockKind.File, ctx: ReadContext) {
    val context = LocalContext.current
    val store = ctx.store
    val view by produceState<FileView>(FileView.Loading, k.src, k.name, store) {
        value = FileView.Loading
        val info = store?.awaitMediaInfo(k.src, k.name)
        value = if (store == null || info == null) FileView.Other else viewOf(context, store, info, k)
    }
    when (val v = view) {
        is FileView.Video -> VideoBlock(key, v.media, k.name)
        is FileView.Audio -> AudioBlock(key, v.media, k.name)
        FileView.Picture -> ImageBlock(MdBlockKind.Image(k.name, k.src), store)
        FileView.Loading, FileView.Other -> OpenRow(k, ctx, loading = v == FileView.Loading)
    }
}

private suspend fun viewOf(context: Context, store: ImpalaStore, info: MediaInfo, k: MdBlockKind.File): FileView {
    val video = info.mime.startsWith("video/")
    if (info.mime.startsWith("image/") && blobId(k.src) != null) return FileView.Picture
    if (!video && !info.mime.startsWith("audio/")) return FileView.Other
    // Voller Speicher o. Ä.: Der Block bleibt eine Zeile zum Öffnen.
    val media = try {
        loadPlayable(context, store, info, k.src, k.name)
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        null
    } ?: return FileView.Other
    return if (video) FileView.Video(media) else FileView.Audio(media)
}

@Composable
private fun OpenRow(k: MdBlockKind.File, ctx: ReadContext, loading: Boolean) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val shape = RoundedCornerShape(Radius.sm)
    val store = ctx.store
    val open: () -> Unit = {
        if (store != null) scope.launch {
            openFile(context, store, k.src, k.name)?.let { Toast.makeText(context, it, Toast.LENGTH_SHORT).show() }
        }
    }
    // Im Editor wählt ein Tipp auf die Zeile den Block aus (Griff, Menü); sonst öffnet er die Datei.
    val tap = if (ctx.onTap == null) Modifier.clickable(onClick = open) else Modifier
    FileRow(
        R.drawable.ic_i_paperclip, k.name.ifEmpty { "Datei" },
        Modifier.padding(vertical = 3.dp).clip(shape).border(1.dp, Impala.colors.edge, shape).then(tap),
    ) { TextButton(open, enabled = !loading) { Text(if (loading) "Lädt…" else "Öffnen") } }
}
