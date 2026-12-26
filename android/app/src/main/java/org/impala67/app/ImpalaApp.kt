package org.impala67.app

import android.app.Application
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import org.impala67.app.ai.SemanticIndex
import org.impala67.app.core.ImpalaStore
import org.impala67.app.settings.DevicePrefs
import org.impala67.app.sync.BackgroundWork
import org.impala67.app.sync.CloudSyncController
import org.impala67.app.sync.DriveController
import uniffi.impala_ffi.ImpalaCore
import java.io.File
import kotlinx.coroutines.flow.MutableStateFlow
import org.impala67.app.share.Incoming

/** Hält den einen Kern der App. Das Öffnen (Checkpoint + Log abspielen) läuft im Hintergrund. */
class ImpalaApp : Application() {
    // Ein fehlgeschlagener Start des Kerns darf Hintergrundarbeit (Sync, Drive) nicht abstürzen lassen;
    // die Startfehler-Anzeige der [MainActivity] zeigt ihn stattdessen.
    val scope = CoroutineScope(
        SupervisorJob() + Dispatchers.Default + CoroutineExceptionHandler { _, e -> android.util.Log.e("Impala67", "Hintergrundfehler", e) },
    )

    lateinit var store: Deferred<ImpalaStore>
        private set

    val prefs by lazy { DevicePrefs(this) }

    /** Shortcut oder „Teilen mit Impala67“, bis die Shell es abgeholt hat ([MainActivity] setzt es). */
    val incoming = MutableStateFlow<Incoming?>(null)

    /** Cloudflare Live-Sync; verbindet erst mit [MainActivity] im Vordergrund. */
    val cloudSync by lazy { CloudSyncController(store, prefs, scope) }

    /** Google-Drive-Backup; Timer laufen nur, solange die App sichtbar ist. */
    val drive by lazy { DriveController(this, store, prefs, scope) }

    /** Semantische Suche (lokales Modell oder Cloud-Quelle); erst beim ersten UI-Zugriff starten. */
    private var semanticInitialized = false
    val semantic: SemanticIndex by lazy {
        semanticInitialized = true
        SemanticIndex(filesDir, cacheDir, store, scope)
    }

    // funktion: shell.kaltstart
    override fun onCreate() {
        super.onCreate()
        org.impala67.app.diag.Profiler.init(this)
        // Choreographer braucht den Hauptthread.
        scope.launch(Dispatchers.Main) { prefs.profiler.collect { org.impala67.app.diag.Profiler.setEnabled(it) } }
        // SharedPreferences- und WorkManager-Initialisierung vom Hauptthread nehmen, um den Start zu beschleunigen.
        scope.launch(Dispatchers.IO) {
            org.impala67.app.diag.Profiler.restore()
            org.impala67.app.heft.HeftLastPage.init(this@ImpalaApp)
            org.impala67.app.heft.HeftLastView.init(this@ImpalaApp)
            BackgroundWork.schedule(this@ImpalaApp)
        }
        // Träge öffnen: Ein reiner WorkManager-Start (z. B. RescheduleReceiver beim Boot) soll die
        // komplette Rust-Datenbank nicht unnötig in den Speicher laden.
        store = scope.async(Dispatchers.IO, start = CoroutineStart.LAZY) {
            // Derselbe Dateiname wie in der vorigen App-Version, damit vorhandene Daten erhalten bleiben.
            val db = File(filesDir, "impala67.db")
            org.impala67.app.diag.Profiler.measure("boot", "coreOpen") { ImpalaStore(ImpalaCore.open(db.absolutePath), scope) }
        }
        // Gemini-Notebook-Anbindung entfernt: ihre alten lokalen Dateien verwerfen (no-op, wenn leer).
        scope.launch(Dispatchers.IO) { File(filesDir, "nlm").deleteRecursively(); deleteSharedPreferences("nlm") }
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (semanticInitialized) semantic.releaseModel()
        org.impala67.app.heft.trimHeftImageCache()
        org.impala67.app.heft.trimHeftThumbnailCache()
        org.impala67.app.editor.MathImages.trim()
    }
}
