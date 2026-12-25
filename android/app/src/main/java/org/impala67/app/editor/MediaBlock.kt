package org.impala67.app.editor

import android.view.TextureView
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import kotlinx.coroutines.delay
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.TextSize
import java.util.Locale

/** Höchste Höhe eines Videos in der Seite (`video.blk-media` in editor.css). */
private val VIDEO_MAX = 480.dp

/** Video in der Seite: Bild auf Schwarz, darunter Abspielen, Stelle, Zeit und Vollbild. */
// funktion: editor.medien-inline
@Composable
internal fun VideoBlock(key: String, media: PlayableMedia, name: String) {
    val c = Impala.colors
    val playback = LocalMediaPlayback.current ?: rememberMediaPlayback()
    var full by rememberSaveable(key) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().padding(vertical = 3.dp)) {
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.xs)).background(Color.Black), horizontalAlignment = Alignment.CenterHorizontally) {
            // Im Vollbild gehört das Bild der großen Ansicht; ein zweites Ziel nähme es ihr weg.
            VideoPicture(key, media, playback, surface = !full, Modifier.heightIn(max = VIDEO_MAX))
            MediaControls(key, media, playback, Color.White) {
                IconButton({ full = true }) { Icon(painterResource(R.drawable.ic_i_fullscreen), "Vollbild", Modifier.size(18.dp), tint = Color.White) }
            }
        }
        if (name.isNotEmpty()) Text(name, Modifier.padding(top = 3.dp), color = c.text2, fontSize = TextSize.xs)
    }
    if (full) FullscreenVideo(key, media, playback) { full = false }
}

/** Audio in der Seite: Name mit Kopfhörer-Symbol, darunter die Bedienung (`audio.blk-media`). */
@Composable
internal fun AudioBlock(key: String, media: PlayableMedia, name: String) {
    val c = Impala.colors
    val playback = LocalMediaPlayback.current ?: rememberMediaPlayback()
    Column(Modifier.fillMaxWidth().padding(vertical = 3.dp).border(1.dp, c.edge, RoundedCornerShape(Radius.sm))) {
        FileRow(R.drawable.ic_i_headphones, name.ifEmpty { "Audio" })
        MediaControls(key, media, playback, c.text)
    }
}

/** Zeile eines Dateiblocks: Symbol, Name, rechts die Aktion (`.blk-file-row`). */
@Composable
internal fun FileRow(icon: Int, name: String, modifier: Modifier = Modifier, action: @Composable () -> Unit = {}) {
    val c = Impala.colors
    Row(modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Icon(painterResource(icon), null, Modifier.size(18.dp), tint = c.text2)
        Text(name, Modifier.weight(1f), color = c.text, fontSize = TextSize.sm, maxLines = 1, overflow = TextOverflow.Ellipsis)
        action()
    }
}

@Composable
private fun VideoPicture(key: String, media: PlayableMedia, playback: MediaPlayback, surface: Boolean, modifier: Modifier = Modifier) {
    val active = playback.current == key
    val aspect = playback.aspect.takeIf { active && it > 0f } ?: media.aspect.takeIf { it > 0f } ?: (16f / 9f)
    Box(modifier.aspectRatio(aspect).clickable(onClickLabel = "Abspielen oder anhalten") { playback.toggle(key, media.uri) }, Alignment.Center) {
        media.poster?.let { Image(remember(it) { it.asImageBitmap() }, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit) }
        if (active && surface) {
            AndroidView(
                factory = { TextureView(it).also(playback::show) },
                modifier = Modifier.fillMaxSize(),
                update = { it.keepScreenOn = playback.playing },
                onRelease = playback::hide,
            )
        }
        if (active && playback.failed) {
            Text("Dieses Format kann hier nicht abgespielt werden.", Modifier.background(Color.Black.copy(alpha = 0.6f)).padding(8.dp), color = Color.White, fontSize = TextSize.sm)
        } else if (!active || !playback.playing) {
            Box(Modifier.size(56.dp).background(Color.Black.copy(alpha = 0.5f), CircleShape), Alignment.Center) {
                Icon(painterResource(R.drawable.ic_i_play), null, Modifier.size(26.dp), tint = Color.White)
            }
        }
    }
}

/** Abspielen, Schieberegler und Zeit; [extra] steht rechts (Vollbild). */
@Composable
private fun MediaControls(key: String, media: PlayableMedia, playback: MediaPlayback, tint: Color, modifier: Modifier = Modifier, extra: @Composable () -> Unit = {}) {
    val active = playback.current == key
    val playing = active && playback.playing
    val duration = playback.durationMs.takeIf { active && it > 0 } ?: media.durationMs
    // Beim Schieben folgt der Regler dem Finger, gesprungen wird erst beim Loslassen.
    var dragged by remember(key) { mutableStateOf<Float?>(null) }
    val position = dragged?.let { (it * duration).toLong() } ?: if (active) playback.positionMs else 0L
    if (playing) LaunchedEffect(playback) { while (true) { playback.tick(); delay(250) } }
    Row(modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        IconButton({ playback.toggle(key, media.uri) }) {
            Icon(painterResource(if (playing) R.drawable.ic_i_pause else R.drawable.ic_i_play), if (playing) "Pause" else "Abspielen", Modifier.size(20.dp), tint = tint)
        }
        Slider(
            value = if (duration > 0) (position.toFloat() / duration).coerceIn(0f, 1f) else 0f,
            onValueChange = { dragged = it },
            modifier = Modifier.weight(1f),
            enabled = duration > 0,
            onValueChangeFinished = {
                dragged?.let { playback.seek(key, media.uri, (it * duration).toLong()) }
                dragged = null
            },
            colors = SliderDefaults.colors(thumbColor = tint, activeTrackColor = tint, inactiveTrackColor = tint.copy(alpha = 0.25f)),
        )
        Text("${clock(position)} / ${clock(duration)}", Modifier.padding(horizontal = 8.dp), color = tint.copy(alpha = 0.8f), fontSize = TextSize.xs)
        extra()
    }
}

/** „3:07“, ab einer Stunde „1:02:03“. */
private fun clock(ms: Long): String {
    val s = ms / 1000
    return if (s >= 3600) String.format(Locale.ROOT, "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60)
    else String.format(Locale.ROOT, "%d:%02d", s / 60, s % 60)
}

@Composable
private fun FullscreenVideo(key: String, media: PlayableMedia, playback: MediaPlayback, onClose: () -> Unit) {
    Dialog(onClose, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        val view = LocalView.current
        LaunchedEffect(view) {
            val window = (view.parent as? DialogWindowProvider)?.window ?: return@LaunchedEffect
            WindowCompat.getInsetsController(window, view).run {
                systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                hide(WindowInsetsCompat.Type.systemBars())
            }
        }
        Column(Modifier.fillMaxSize().background(Color.Black)) {
            Box(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) { VideoPicture(key, media, playback, surface = true) }
            MediaControls(key, media, playback, Color.White, Modifier.padding(horizontal = 12.dp, vertical = 8.dp)) {
                IconButton(onClose) { Icon(painterResource(R.drawable.ic_i_x), "Vollbild beenden", Modifier.size(20.dp), tint = Color.White) }
            }
        }
    }
}
