package org.impala67.app.sync

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.impala67.app.core.ImpalaStore
import org.impala67.app.diag.Profiler
import org.impala67.app.heft.HeftActivity
import org.impala67.app.settings.DevicePrefs
import org.json.JSONObject
import uniffi.impala_ffi.CloudSync
import uniffi.impala_ffi.ServerAction
import uniffi.impala_ffi.SyncFailure
import uniffi.impala_ffi.SyncListener
import uniffi.impala_ffi.SyncUiPhase
import uniffi.impala_ffi.SyncUiState
import uniffi.impala_ffi.formatSyncUsage
import uniffi.impala_ffi.generateSyncKey
import uniffi.impala_ffi.syncReconnectDelayMs
import uniffi.impala_ffi.syncRetryDelayMs
import uniffi.impala_ffi.syncUiView
import uniffi.impala_ffi.wsPingIntervalMs
import uniffi.impala_ffi.wsPingMessage
import java.util.concurrent.atomic.AtomicBoolean

/** Fortschritt eines Durchgangs (Etappe, z. B. Abrufen/Senden/Dateien). */
data class SyncProgress(val label: String, val current: Long, val total: Long) {
    val percent: Int get() = if (total > 0) (current * 100 / total).toInt().coerceIn(0, 100) else 0
}

/** Alles, was die Einstellungen über den Cloudflare-Sync zeigen. */
data class CloudSyncUi(
    /** Zustand und Texte aus dem Kern (`syncUiView`), leer bis zum ersten Lesen. */
    val state: SyncUiState = SyncUiState.DISCONNECTED,
    val label: String = "",
    val detail: String = "",
    val progress: SyncProgress? = null,
    /** Leer bis zum ersten Lesen (der Kern lädt im Hintergrund, nicht im Hauptthread). */
    val usage: String = "",
    /** Worker-URL und Schlüssel aus den Kern-Einstellungen (`cfUrl`, `cfSyncKey`). */
    val url: String = "",
    val syncKey: String = "",
) {
    val configured: Boolean get() = syncKey.isNotBlank()
    val active: Boolean get() = state != SyncUiState.DISCONNECTED && state != SyncUiState.ERROR
}

/**
 * Cloudflare Live-Sync (web/sync-cloudflare.js): Der ganze Ablauf läuft im Rust-Kern ([CloudSync]);
 * hier liegen nur WebSocket, Ping, Neuaufbau und Wiederholversuche. Läuft, solange die App sichtbar
 * ist ([onForeground]/[onBackground]); beim Zurückkehren holt ein Durchgang alles nach.
 */
class CloudSyncController(
    private val storeAsync: Deferred<ImpalaStore>,
    private val prefs: DevicePrefs,
    private val scope: CoroutineScope,
) {
    private val _ui = MutableStateFlow(CloudSyncUi())
    val ui: StateFlow<CloudSyncUi> = _ui

    private val http = OkHttpClient()
    private val lock = Mutex()
    @Volatile private var sync: CloudSync? = null
    @Volatile private var socket: WebSocket? = null
    /** Der Server hat auf diesem WebSocket geantwortet; erst dann steht „Live verbunden“ da. */
    @Volatile private var live = false
    private var pingJob: Job? = null
    private var reconnectJob: Job? = null
    private var debounceJob: Job? = null
    private var reconnectAttempt = 0
    @Volatile private var foreground = false

    /** Ein Durchgang zur Zeit; Anfragen währenddessen werden zu einem weiteren zusammengefasst. */
    private val requests = Channel<Unit>(Channel.CONFLATED)
    private val forceAll = AtomicBoolean(false)

    /** Zählt beendete Durchgänge (für [backgroundPass]). */
    private val passes = MutableStateFlow(0L)

    init {
        scope.launch { runPasses() }
        scope.launch {
            val store = storeAsync.await()
            _ui.update { if (it.usage.isEmpty()) it.copy(usage = formatSyncUsage(0.0)) else it }
            _ui.update { if (it.label.isEmpty()) it.showing(SyncUiPhase.NotConfigured) else it }
            refreshSettings(store)
            store.changes.collect { if (it.everything || it.settings) refreshSettings(store) }
        }
    }

    /** App sichtbar: verbinden, falls dieses Gerät gekoppelt ist (Schlüssel in [DevicePrefs]). */
    fun onForeground() {
        foreground = true
        scope.launch {
            val key = prefs.cfSyncKey.first()
            if (key.isNotBlank()) lock.withLock { connectLocked(key) }
        }
    }

    /** App im Hintergrund: WebSocket schließen (Akku); der Kern bleibt verbunden. */
    fun onBackground() {
        foreground = false
        // Schnell wieder zurück: Das Schließen darf den Socket der sichtbaren App nicht mehr treffen.
        scope.launch { lock.withLock { if (!foreground) closeSocket() } }
    }

    /**
     * „Verbinden“: prüft den Schlüssel, speichert URL und Schlüssel wie die PWA in den Einstellungen
     * und auf dem Gerät, dann erster Durchgang. Liefert eine Fehlermeldung oder `null`.
     */
    suspend fun configure(url: String, key: String): String? {
        val trimmed = key.trim()
        if (trimmed.isEmpty()) return "Bitte gib einen Sync-Schlüssel ein oder generiere einen neuen."
        return lock.withLock {
            disconnectLocked()
            val error = connectLocked(trimmed, url.trim())
            if (error == null) {
                prefs.setCfSyncKey(trimmed)
                storeAsync.await().write {
                    it.updateSettings(JSONObject(mapOf("cfUrl" to url.trim(), "cfSyncKey" to trimmed)).toString())
                }
            }
            error
        }
    }

    /** „Trennen“: Der Schlüssel bleibt in den Einstellungen, das Gerät verbindet aber nicht mehr von selbst. */
    suspend fun disconnect() {
        lock.withLock { disconnectLocked() }
        prefs.setCfSyncKey("")
        show(SyncUiPhase.Disconnected)
    }

    /**
     * Ein Durchgang aus dem Hintergrund ([BackgroundSyncWorker]), ohne WebSocket: nur wenn dieses
     * Gerät gekoppelt ist. Wartet, bis der Durchgang fertig ist; `false` bei Fehler.
     */
    suspend fun backgroundPass(): Boolean {
        val key = prefs.cfSyncKey.first()
        if (key.isBlank()) return true
        val before = passes.value
        val error = lock.withLock { connectLocked(key) }
        if (error != null) return false
        syncNow()
        return withTimeoutOrNull(BACKGROUND_PASS_TIMEOUT_MS) { passes.first { it > before } } != null &&
            _ui.value.state != SyncUiState.ERROR
    }

    /** Durchgang jetzt (z. B. „Jetzt synchronisieren“ oder nach einer Server-Nachricht). */
    fun syncNow(all: Boolean = false) {
        if (all) forceAll.set(true)
        requests.trySend(Unit)
    }

    /** „Cloud-Stand leeren“: alle Pakete und Dateien auf dem Server löschen, dann alles neu senden. */
    suspend fun resetCloud(): String? {
        val current = sync ?: return "Bitte zuerst verbinden."
        return try {
            withContext(Dispatchers.IO) { current.resetCloud() }
            syncNow(all = true)
            null
        } catch (e: SyncFailure) {
            e.message ?: "Löschen fehlgeschlagen."
        }
    }

    fun newKey(): String = generateSyncKey()

    /** Bis zu welcher lokalen seq alles hochgeladen ist; `null`, wenn dieses Gerät nicht gekoppelt ist (backup-status.js). */
    suspend fun uploadedSeq(): ULong? {
        if (prefs.cfSyncKey.first().isBlank()) return null
        val current = sync ?: return 0uL
        return withContext(Dispatchers.IO) { runCatching { current.status().lastUploadedSeq }.getOrDefault(0uL) }
    }

    // --- intern ---

    /** Neuer Stand; Fortschritt gehört nur zum laufenden Durchgang. */
    private fun show(phase: SyncUiPhase) = _ui.update { it.showing(phase) }

    private fun CloudSyncUi.showing(phase: SyncUiPhase): CloudSyncUi {
        val view = syncUiView(phase)
        return copy(state = view.state, label = view.label, detail = view.detail, progress = null)
    }

    private fun failed(reason: String, unreachable: Boolean = false, quota: Boolean = false) =
        show(SyncUiPhase.Failed(reason, unreachable, quota))

    private suspend fun refreshSettings(store: ImpalaStore) {
        val s = runCatching { store.write { it.storedSettings() } }.getOrNull() ?: return
        _ui.update { it.copy(url = s.cfUrl, syncKey = s.cfSyncKey) }
        autoConnect(s.cfUrl, s.cfSyncKey)
    }

    /**
     * Neuer Schlüssel in den Einstellungen (z. B. über Drive von einem anderen Gerät), dieses Gerät
     * ist aber nicht gekoppelt: gleich verbinden. Ein schon bekannter Schlüssel (nach „Trennen“ oder
     * beim ersten Start nach dem Update) verbindet nicht von selbst.
     */
    private fun autoConnect(url: String, key: String) {
        scope.launch {
            val seen = prefs.cfSeenKey.first()
            if (seen == key) return@launch
            prefs.setCfSeenKey(key)
            if (seen == null || key.isBlank() || prefs.cfSyncKey.first().isNotBlank()) return@launch
            configure(url, key)
        }
    }

    /**
     * Leitet den Schlüssel ab (PBKDF2, bis ~1 s), erster Durchgang, dann WebSocket. Ohne [url] gilt die
     * gespeicherte – aus dem Kern gelesen, denn [ui] ist beim App-Start oder im Worker noch leer, und mit
     * leerer URL liefe ein eigener Worker bis zum Prozessende gegen den Standard-Server.
     */
    private suspend fun connectLocked(key: String, url: String? = null): String? {
        if (sync != null) {
            if (foreground && socket == null) openSocket()
            return null
        }
        val store = storeAsync.await()
        show(SyncUiPhase.Connecting)
        val created = try {
            withContext(Dispatchers.IO) {
                CloudSync(store.core, key, (url ?: store.core.storedSettings().cfUrl).ifBlank { null }, listener)
            }
        } catch (e: SyncFailure) {
            val message = e.message ?: "Ungültiger Sync-Schlüssel."
            show(SyncUiPhase.SetupFailed(message))
            return message
        }
        sync = created
        _ui.update { it.copy(usage = created.status().usageText) }
        syncNow()
        if (foreground) openSocket()
        return null
    }

    private fun disconnectLocked() {
        closeSocket()
        reconnectJob?.cancel()
        debounceJob?.cancel()
        sync?.let { it.stop(); it.close() }
        sync = null
    }

    private val listener = object : SyncListener {
        override fun onProgress(label: String, current: ULong, total: ULong) {
            _ui.update { it.copy(progress = SyncProgress(label, current.toLong(), total.toLong())) }
        }

        // Lokale Änderung: kurz bündeln; beim Schreiben im Heft warten, bis 3,5 s Ruhe herrscht.
        override fun onSyncNeeded() {
            debounceJob?.cancel()
            debounceJob = scope.launch {
                delay(CHANGE_DEBOUNCE_MS)
                while (HeftActivity.isWriting(HEFT_QUIET_MS)) {
                    delay(500L)
                }
                syncNow()
            }
        }
    }

    // funktion: einstellungen.cloudflare-sync
    private suspend fun runPasses() {
        for (ignored in requests) {
            val current = sync ?: continue
            show(SyncUiPhase.Syncing)
            var attempt = 0u
            // Gilt für alle Versuche dieses Durchgangs, nicht nur den ersten.
            val all = forceAll.getAndSet(false)
            // Nach „Trennen“ oder neuem Schlüssel gehört ein auslaufender Durchgang nicht mehr zur Anzeige.
            while (sync === current) {
                try {
                    val report = withContext(Dispatchers.IO) {
                        Profiler.measure("cloudflare", "sync") { current.sync(all) }
                    }
                    if (sync !== current) break
                    val usage = current.status().usageText
                    _ui.update { it.showing(SyncUiPhase.Synced(live, report.conflicts)).copy(usage = usage) }
                    break
                } catch (_: SyncFailure.Stopped) {
                    break
                } catch (e: SyncFailure.Failed) {
                    if (sync !== current) break
                    if (e.retryable && attempt < MAX_RETRIES) {
                        attempt++
                        val wait = syncRetryDelayMs(attempt)
                        show(SyncUiPhase.Retrying(wait))
                        delay(wait.toLong())
                        if (sync === current) show(SyncUiPhase.Syncing)
                        continue
                    }
                    failed(e.reason, unreachable = e.retryable && e.status == null, quota = e.quota)
                    break
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    // Auch „object has already been destroyed“: `disconnectLocked` schließt den Kern-Sync, während
                    // dieser Durchgang noch läuft. Ungefangen endete diese Schleife – kein Sync mehr bis zum Neustart.
                    if (sync === current) failed(e.message.orEmpty())
                    break
                }
            }
            passes.update { it + 1 }
        }
    }

    private fun openSocket() {
        val current = sync ?: return
        _ui.update { if (it.state == SyncUiState.SYNCING || it.state == SyncUiState.ERROR) it else it.showing(SyncUiPhase.Connecting) }
        val request = Request.Builder().url(current.wsUrl()).build()
        socket = http.newWebSocket(request, object : WebSocketListener() {
            @Volatile private var heard = true

            override fun onOpen(webSocket: WebSocket, response: Response) {
                webSocket.send(current.wsAuthMessage())
                pingJob?.cancel()
                pingJob = scope.launch {
                    while (isActive) {
                        delay(wsPingIntervalMs().toLong())
                        // Kein Pong seit dem letzten Ping (WLAN-Wechsel): Die Leitung ist tot, OkHttp meldet das
                        // oft erst nach vielen Minuten. So lange fehlten die Änderungen der anderen Geräte.
                        if (!heard) { lost(webSocket); break }
                        heard = false
                        webSocket.send(wsPingMessage())
                    }
                }
            }

            override fun onMessage(webSocket: WebSocket, text: String) {
                heard = true
                scope.launch(Dispatchers.IO) {
                    when (val action = runCatching { current.handleServerMessage(text) }.getOrNull()) {
                        is ServerAction.Sync -> syncNow(action.forceAll)
                        is ServerAction.Rejected -> {
                            show(SyncUiPhase.Rejected(action.message))
                            lock.withLock { if (socket === webSocket) closeSocket() }
                            return@launch
                        }
                        else -> Unit
                    }
                    if (!live && socket === webSocket) {
                        live = true
                        reconnectAttempt = 0
                        _ui.update { if (it.state == SyncUiState.SYNCING) it else it.showing(SyncUiPhase.Live) }
                    }
                }
            }

            // Schließt der Server, meldet OkHttp nur das; `onClosed` kommt erst, wenn auch wir schließen.
            // Ohne das blieb „Verbunden“ stehen, und der Live-Sync schwieg.
            override fun onClosing(webSocket: WebSocket, code: Int, reason: String) = lost(webSocket)

            override fun onClosed(webSocket: WebSocket, code: Int, reason: String) = lost(webSocket)

            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) = lost(webSocket)
        })
    }

    /** Verbindung weg (Netz, Server): mit wachsender Pause neu aufbauen, solange die App sichtbar ist. */
    private fun lost(webSocket: WebSocket) {
        scope.launch {
            lock.withLock {
                if (socket !== webSocket) return@launch
                closeSocket()
                if (!foreground || sync == null) return@launch
                _ui.update { if (it.state == SyncUiState.ERROR || it.state == SyncUiState.SYNCING) it else it.showing(SyncUiPhase.Connecting) }
                reconnectJob?.cancel()
                reconnectJob = scope.launch {
                    delay(syncReconnectDelayMs((++reconnectAttempt).toUInt()).toLong())
                    lock.withLock { if (foreground && sync != null && socket == null) { openSocket(); syncNow() } }
                }
            }
        }
    }

    private fun closeSocket() {
        pingJob?.cancel()
        socket?.close(1000, null)
        socket = null
        live = false
    }

    private companion object {
        const val CHANGE_DEBOUNCE_MS = 1_500L
        const val HEFT_QUIET_MS = 3_500L
        const val MAX_RETRIES = 5u
        const val BACKGROUND_PASS_TIMEOUT_MS = 8 * 60_000L
    }
}
