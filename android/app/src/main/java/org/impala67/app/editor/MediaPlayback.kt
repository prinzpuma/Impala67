package org.impala67.app.editor

import android.content.Context
import android.net.Uri
import android.view.TextureView
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.exoplayer.ExoPlayer

/**
 * Player einer Seite: Alle Video- und Audioblöcke teilen sich einen, es läuft also immer nur eine Datei. Er gehört
 * der Seite und nicht dem Block, damit der Ton beim Scrollen weiterläuft (die Liste baut Blöcke außer Sicht ab).
 */
@Stable
internal class MediaPlayback(private val context: Context) {
    private var player: ExoPlayer? = null
    /** Stelle, an der ein Block verlassen wurde, bis er wieder dran ist. */
    private val resume = HashMap<String, Long>()

    /** Block, der gerade geladen ist (spielt oder pausiert). */
    var current by mutableStateOf<String?>(null); private set
    var playing by mutableStateOf(false); private set
    var positionMs by mutableLongStateOf(0L); private set
    var durationMs by mutableLongStateOf(0L); private set
    /** Seitenverhältnis des laufenden Videos, 0 = noch unbekannt. */
    var aspect by mutableFloatStateOf(0f); private set
    var failed by mutableStateOf(false); private set

    private val listener = object : Player.Listener {
        override fun onEvents(p: Player, events: Player.Events) = read(p)
        override fun onVideoSizeChanged(size: VideoSize) {
            if (size.width > 0 && size.height > 0) aspect = size.width * size.pixelWidthHeightRatio / size.height
        }
        override fun onPlayerError(error: PlaybackException) { failed = true }
    }

    private fun read(p: Player) {
        playing = p.playWhenReady && (p.playbackState == Player.STATE_READY || p.playbackState == Player.STATE_BUFFERING)
        positionMs = p.currentPosition.coerceAtLeast(0)
        durationMs = p.duration.takeIf { it != C.TIME_UNSET } ?: 0
    }

    private fun open(): ExoPlayer = player ?: ExoPlayer.Builder(context.applicationContext).build().also {
        val audio = AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build()
        // Andere Musik anhalten und beim Abziehen der Kopfhörer pausieren.
        it.setAudioAttributes(audio, true)
        it.setHandleAudioBecomingNoisy(true)
        it.addListener(listener)
        player = it
    }

    private fun load(key: String, uri: Uri): ExoPlayer {
        val p = open()
        if (current == key) return p
        current?.let { resume[it] = if (p.playbackState == Player.STATE_ENDED) 0 else p.currentPosition }
        current = key
        aspect = 0f
        failed = false
        p.playWhenReady = false
        p.setMediaItem(MediaItem.fromUri(uri), resume[key] ?: 0)
        p.prepare()
        return p
    }

    fun toggle(key: String, uri: Uri) {
        if (current == key && playing) { pause(); return }
        val p = load(key, uri)
        if (p.playbackState == Player.STATE_ENDED) p.seekTo(0)
        if (p.playbackState == Player.STATE_IDLE) { failed = false; p.prepare() }
        p.play()
    }

    fun seek(key: String, uri: Uri, ms: Long) {
        load(key, uri).seekTo(ms)
        positionMs = ms
    }

    /** Stand für die Zeitanzeige; die Bedienelemente rufen das während der Wiedergabe auf. */
    fun tick() { player?.let(::read) }

    fun pause() { player?.pause() }

    fun show(view: TextureView) { open().setVideoTextureView(view) }
    fun hide(view: TextureView) { player?.clearVideoTextureView(view) }

    /** Block gelöscht: nicht unsichtbar weiterspielen. */
    fun stop() {
        player?.run { stop(); clearMediaItems() }
        current = null
        playing = false
    }

    fun release() {
        player?.release()
        player = null
        current = null
        playing = false
    }
}

/** Player der Seite; ohne ihn (Karten, Chat) hat jeder Block seinen eigenen. */
internal val LocalMediaPlayback = staticCompositionLocalOf<MediaPlayback?> { null }

/** Player, der beim Verlassen der App pausiert und mit dem Composable endet. Er entsteht erst beim ersten Abspielen. */
@Composable
internal fun rememberMediaPlayback(): MediaPlayback {
    val context = LocalContext.current
    val playback = remember(context) { MediaPlayback(context) }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { playback.pause() }
    DisposableEffect(playback) { onDispose { playback.release() } }
    return playback
}
