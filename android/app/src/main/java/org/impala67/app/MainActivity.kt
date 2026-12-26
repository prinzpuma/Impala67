package org.impala67.app

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.flow.first
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import org.impala67.app.editor.MathImages
import org.impala67.app.settings.AccentColor
import org.impala67.app.settings.Density
import org.impala67.app.settings.FontScale
import org.impala67.app.settings.ThemeMode
import org.impala67.app.ui.theme.Appearance
import org.impala67.app.ui.theme.DarkStyle
import org.impala67.app.settings.resolve
import androidx.compose.runtime.produceState
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.impala67.app.core.ImpalaStore
import org.impala67.app.share.toIncoming
import org.impala67.app.ui.shell.AppShell
import org.impala67.app.ui.theme.ImpalaTheme

/** Einzige Activity: Compose von Rand zu Rand, Startbild bis der Kern geladen ist. */
class MainActivity : ComponentActivity() {
    private var firstStart = true
    private var deferredStartJob: Job? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        val app = application as ImpalaApp
        app.store.start()
        // Startbild höchstens 12 s; danach zeigt [StartWaiting] den Hinweis „Der Start dauert ungewöhnlich lange“.
        val started = android.os.SystemClock.uptimeMillis()
        installSplashScreen().setKeepOnScreenCondition { !app.store.isCompleted && android.os.SystemClock.uptimeMillis() - started < SLOW_START_MS }
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        // Aus „Zuletzt verwendet“ kommt der alte Intent erneut: Ein geteilter Text oder ein neues Heft
        // entstünde sonst bei jedem Zurückkehren noch einmal.
        val fromHistory = (intent?.flags ?: 0) and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        if (savedInstanceState == null && !fromHistory) intent?.toIncoming()?.let { app.incoming.value = it }
        askNotificationsOnce(app)
        setContent {
            val mode by app.prefs.themeMode.collectAsState(ThemeMode.SYSTEM)
            val darkStyle by app.prefs.darkStyle.collectAsState(DarkStyle.GRAPHIT)
            val accent by app.prefs.accent.collectAsState(AccentColor.WALLPAPER)
            val dark = if (mode == ThemeMode.SYSTEM) isSystemInDarkTheme() else mode == ThemeMode.DARK
            // Statusleisten-Symbole folgen dem App-Design, nicht dem System (sonst dunkel auf dunkel).
            val view = LocalView.current
            val hideBars by app.prefs.hideSystemBars.collectAsState(true)
            SideEffect {
                WindowCompat.getInsetsController(window, view).apply {
                    isAppearanceLightStatusBars = !dark
                    isAppearanceLightNavigationBars = !dark
                    // Vollbild: Leisten weg, die App nutzt die ganze Höhe; Wischen vom Rand blendet sie kurz ein.
                    systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                    if (hideBars) hide(WindowInsetsCompat.Type.systemBars()) else show(WindowInsetsCompat.Type.systemBars())
                }
            }
            val density by app.prefs.density.collectAsState(Density.DEFAULT)
            val fontScale by app.prefs.fontScale.collectAsState(FontScale.NORMAL)
            val reduceMotion by app.prefs.reduceMotion.collectAsState(false)
            ImpalaTheme(
                dark = dark,
                darkStyle = darkStyle,
                accent = accent.resolve(dark),
                fontScale = fontScale.factor,
                appearance = Appearance(compact = density == Density.COMPACT, reduceMotion = reduceMotion),
            ) {
                val store by produceState<Result<ImpalaStore>?>(null) { value = runCatching { app.store.await() } }
                val result = store
                // Erst wenn die App steht und die ersten Bilder durch sind: Chromium-WebView nicht beim Start bremsen lassen.
                LaunchedEffect(result != null) {
                    if (result != null) {
                        delay(2500L)
                        runCatching { MathImages.warmUp(app) }
                    }
                }
                when {
                    result == null -> StartWaiting()
                    result.isFailure -> StartError(result.exceptionOrNull())
                    else -> AppShell(result.getOrThrow(), app.prefs)
                }
            }
        }
    }

    private val notificationPermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    /** Für die Lern-Erinnerung (ab Android 13 nötig); gefragt wird nur beim ersten Start. */
    private fun askNotificationsOnce(app: ImpalaApp) {
        if (Build.VERSION.SDK_INT < 33) return
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return
        lifecycleScope.launch {
            if (app.prefs.notificationsAsked.first()) return@launch
            app.prefs.setNotificationsAsked()
            notificationPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    /** Shortcut oder Teilen, während die App schon läuft (`singleTask`). */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        intent.toIncoming()?.let { (application as ImpalaApp).incoming.value = it }
    }

    /** Sichtbar: Live-Sync verbinden und nachholen, was auf anderen Geräten geändert wurde. */
    override fun onStart() {
        super.onStart()
        org.impala67.app.diag.Profiler.setRunning(true)
        val app = application as ImpalaApp
        fun startBackgroundServices() {
            app.cloudSync.onForeground()
            app.drive.onForeground()
            app.scope.launch { org.impala67.app.heft.ink.HeftIndexer.startBackgroundScan(app.store.await(), app.scope) }
        }
        // Beim allerersten Start kurz warten, damit Sync, Drive und Indexer nicht mit den ersten Bildern konkurrieren.
        if (firstStart) {
            firstStart = false
            deferredStartJob?.cancel()
            deferredStartJob = lifecycleScope.launch {
                delay(1500L)
                if (lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) startBackgroundServices()
            }
        } else {
            startBackgroundServices()
        }
    }

    /** Start-Schnappschuss beim Wechsel in den Hintergrund: der nächste Start spielt weniger Events ab. */
    override fun onStop() {
        super.onStop()
        org.impala67.app.diag.Profiler.setRunning(false)
        org.impala67.app.heft.ink.HeftIndexer.stopBackgroundScan()
        deferredStartJob?.cancel()
        deferredStartJob = null
        val app = application as ImpalaApp
        app.cloudSync.onBackground()
        app.drive.onBackground()
        if (app.store.isCompleted) app.scope.launch(Dispatchers.IO) { runCatching { app.store.await().core.saveCheckpoint() } }
    }
}
