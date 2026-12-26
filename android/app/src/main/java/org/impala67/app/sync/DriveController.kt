package org.impala67.app.sync

import android.accounts.Account
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import com.google.android.gms.auth.api.identity.AuthorizationClient
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.AuthorizationResult
import com.google.android.gms.auth.api.identity.ClearTokenRequest
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.Scope
import com.google.android.gms.tasks.Tasks
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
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
import org.impala67.app.core.ImpalaStore
import org.impala67.app.heft.HeftActivity
import org.impala67.app.settings.DevicePrefs
import uniffi.impala_ffi.Changes
import uniffi.impala_ffi.DriveChangeStep
import uniffi.impala_ffi.DriveChangeTimer
import uniffi.impala_ffi.DriveFailure
import uniffi.impala_ffi.DriveModeInfo
import uniffi.impala_ffi.DriveProgress
import uniffi.impala_ffi.DriveReport
import uniffi.impala_ffi.DriveSync
import uniffi.impala_ffi.DriveTimerStep
import uniffi.impala_ffi.DriveTokens
import java.util.concurrent.TimeUnit

/** Was die Einstellungen über Google Drive zeigen (driveContent in settings-renderer.js). */
data class DriveUi(
    val connected: Boolean = false,
    /** Angemeldet gewesen, Google verlangt aber eine neue Zustimmung. */
    val needsLogin: Boolean = false,
    val running: Boolean = false,
    val progress: String = "",
    /** Anteil 0…1 der laufenden Etappe; `null`: unbestimmter Balken. */
    val fraction: Float? = null,
    /** Im laufenden Durchgang empfangene Bytes. */
    val loadedBytes: Long = 0,
    val email: String = "",
    /** ISO-Zeit des letzten erfolgreichen Syncs. */
    val lastOk: String? = null,
    /** Letzte Meldung (Fehler oder Ergebnis), sonst leer. */
    val message: String = "",
    /** Laufende Nummer der letzten Toast-Meldung (Fehler oder Abschluss). */
    val noticeSeq: Int = 0,
    val noticeText: String? = null,
    val noticeError: Boolean = false,
    /** App-Ordner und Konto in Bytes, sobald bekannt. */
    val appBytes: Double? = null,
    val usedBytes: Double? = null,
    val limitBytes: Double? = null,
)

/** Ergebnis von [DriveController.connect]: verbunden, Fehlermeldung oder Google-Zustimmung nötig. */
sealed interface DriveConnect {
    data object Done : DriveConnect
    data class Error(val message: String) : DriveConnect
    /** Zustimmungsfenster starten und das Ergebnis an [DriveController.completeConsent] geben. */
    data class NeedsConsent(val intent: PendingIntent) : DriveConnect
}

/**
 * Google-Drive-Backup (web/drive.js): Ablauf, Formate und Konflikte im Rust-Kern ([DriveSync]);
 * hier nur Anmeldung (Play-Services-Autorisierung, Bereich `drive.appdata`) und Timer. Anders als im
 * Web erneuert Android das Token still, solange die Zustimmung besteht.
 *
 * Voraussetzung: Ein OAuth-Client „Android“ (Paket `org.impala67.app` + SHA-1 des Signaturschlüssels)
 * im **selben** Google-Cloud-Projekt wie die Web-Client-ID der PWA – nur dann sehen beide denselben
 * App-Ordner in Drive.
 */
class DriveController(
    context: Context,
    private val storeAsync: Deferred<ImpalaStore>,
    private val prefs: DevicePrefs,
    private val scope: CoroutineScope,
) {
    private val auth: AuthorizationClient = Identity.getAuthorizationClient(context.applicationContext)

    /**
     * Mit bekanntem Konto fragt Google nicht erneut nach: Ohne `setAccount` verlangt `authorize()`
     * bei mehreren Google-Konten auf dem Gerät jedes Mal die Kontowahl – die stille Erneuerung
     * scheiterte dann nach jedem App-Neustart, und man musste sich neu anmelden.
     */
    @Volatile private var accountEmail = ""
    private fun request(email: String = accountEmail): AuthorizationRequest = AuthorizationRequest.builder()
        .setRequestedScopes(listOf(Scope(DRIVE_SCOPE)))
        .apply { if (email.isNotEmpty()) setAccount(Account(email, ACCOUNT_TYPE)) }
        .build()

    private val _ui = MutableStateFlow(DriveUi())
    val ui: StateFlow<DriveUi> = _ui

    private val lock = Mutex()
    private var drive: DriveSync? = null
    private var intervalJob: Job? = null
    @Volatile private var intervalUsed = 0L
    private val changeTimer = DriveChangeTimer()
    private var changeJob: Job? = null
    @Volatile private var foreground = false

    @Volatile private var token: String? = null
    @Volatile private var tokenAt = 0L

    init {
        scope.launch {
            accountEmail = prefs.driveEmail.first()
            if (prefs.driveConnected.first()) {
                _ui.update { it.copy(email = accountEmail) }
                lock.withLock { ensureDrive() }
                refreshStatus()
            }
        }
        scope.launch {
            val store = storeAsync.await()
            store.changes.collect { onChanges(store, it) }
        }
    }

    /** App sichtbar: einmal syncen und den Intervall-Timer starten. */
    fun onForeground() {
        foreground = true
        scope.launch {
            if (!prefs.driveConnected.first()) return@launch
            sync(userInitiated = false)
            startInterval()
        }
    }

    /** Hintergrund: Timer anhalten, eigenes Änderungspaket noch hochladen (Kurzweg). */
    fun onBackground() {
        foreground = false
        intervalJob?.cancel()
        changeJob?.cancel()
        val current = drive ?: return
        scope.launch(Dispatchers.IO) { runCatching { current.flushUpload() } }
    }

    /**
     * „Verbinden“ / „Anmelden“ (bewusster Klick): Zustimmung holen. Braucht Google ein Fenster,
     * kommt [DriveConnect.NeedsConsent] zurück; sonst wird gleich synchronisiert.
     */
    suspend fun connect(): DriveConnect = try {
        // Bewusste Anmeldung: Kontowahl zulassen (anderes Konto möglich).
        val result = withContext(Dispatchers.IO) { Tasks.await(auth.authorize(request(email = "")), AUTH_TIMEOUT_S, TimeUnit.SECONDS) }
        if (result.hasResolution()) DriveConnect.NeedsConsent(result.pendingIntent!!) else finishLogin(result)
    } catch (e: Exception) {
        DriveConnect.Error(e.localizedMessage ?: "Google-Anmeldung fehlgeschlagen.")
    }

    /** Ergebnis des Zustimmungsfensters (`null`: abgebrochen). */
    suspend fun completeConsent(data: Intent?): DriveConnect {
        if (data == null) return DriveConnect.Error("Anmeldung abgebrochen.")
        return try {
            finishLogin(auth.getAuthorizationResultFromIntent(data))
        } catch (e: Exception) {
            DriveConnect.Error(e.localizedMessage ?: "Google-Anmeldung fehlgeschlagen.")
        }
    }

    /** „Abmelden“: Token verwerfen; die Daten auf dem Gerät und in Drive bleiben. */
    suspend fun logout() {
        lock.withLock {
            intervalJob?.cancel()
            changeJob?.cancel()
            drive?.let { it.stop(); it.close() }
            drive = null
            token?.let { t -> withContext(Dispatchers.IO) { runCatching { Tasks.await(auth.clearToken(ClearTokenRequest.builder().setToken(t).build())) } } }
            token = null
        }
        prefs.setDriveConnected(false)
        _ui.value = DriveUi()
    }

    /**
     * Geltender Modus (`backup`: nur hochladen, `sync`: auch abholen) und ob „Sync“ wählbar ist (nur ohne
     * Cloudflare-Schlüssel). `null` ohne Drive-Verbindung.
     */
    fun modeInfo(): DriveModeInfo? = drive?.mode()

    /**
     * „Jetzt synchronisieren“ bzw. ein Timer-Durchgang. Läuft schon einer, passiert nichts.
     * [restore]: „Aus Drive wiederherstellen“ – holt alles Fehlende, auch im Backup-Modus.
     */
    suspend fun sync(restore: Boolean = false, userInitiated: Boolean = true) =
        run(restore, storage = true, userInitiated = userInitiated)

    /** [storage]: danach auch die Speicherbelegung neu abfragen (mehrere Anfragen an Drive). */
    private suspend fun run(restore: Boolean, storage: Boolean, userInitiated: Boolean) {
        val current = lock.withLock { ensureDrive() } ?: return
        if (_ui.value.running) return
        val wasNeedsLogin = _ui.value.needsLogin
        _ui.update { it.copy(running = true, progress = "", fraction = null, loadedBytes = 0, message = "") }
        // Geladene Menge laufend zeigen: Ein großer Remote-Stand ist ein einziger langer Download.
        val ticker = scope.launch(Dispatchers.IO) {
            while (isActive) {
                delay(LOADED_TICK_MS)
                // Beim Abmelden geschlossen: Der Aufruf wirft dann.
                val bytes = runCatching { current.status().loadedBytes.toLong() }.getOrNull() ?: break
                _ui.update { it.copy(loadedBytes = bytes) }
            }
        }
        try {
            val report = withContext(Dispatchers.IO) { if (restore) current.restore(progress) else current.sync(progress) }
            val clock = report.clockWarningMinutes?.let { " · Geräteuhr weicht $it Minuten ab" }.orEmpty()
            val conflicts = if (report.conflicts > 0uL) " · ${report.conflicts} Konflikt(e)" else ""
            _ui.update { it.copy(needsLogin = false, message = report.label + conflicts + clock) }
            if (userInitiated || report.clockWarningMinutes != null) {
                val (text, isError) = noticeFor(report, restore)
                emitNotice(text, isError)
            }
            // Konto nachtragen, falls es bei der Anmeldung unbekannt blieb: Nur damit fällt ein Kontowechsel auf.
            if (accountEmail.isEmpty()) {
                val known = withContext(Dispatchers.IO) { runCatching { current.accountEmail() }.getOrNull() }
                if (!known.isNullOrEmpty()) {
                    prefs.setDriveEmail(known)
                    accountEmail = known
                    _ui.update { if (it.connected) it.copy(email = known) else it }
                }
            }
        } catch (_: DriveFailure.SessionExpired) {
            _ui.update { it.copy(needsLogin = true, message = "Sitzung abgelaufen — bitte erneut anmelden.") }
            if (userInitiated || !wasNeedsLogin) {
                emitNotice("Google Drive: Sitzung abgelaufen — bitte erneut anmelden.", isError = true)
            }
        } catch (_: DriveFailure.Stopped) {
        } catch (e: DriveFailure.Failed) {
            _ui.update { it.copy(message = if (e.offline) "Offline · wartet" else e.reason) }
            if (userInitiated) {
                val text = if (e.offline) "Google Drive: offline — Änderungen warten." else "Google Drive fehlgeschlagen: ${e.reason}"
                emitNotice(text, isError = true)
            }
        } finally {
            ticker.cancel()
            _ui.update { it.copy(running = false, progress = "", fraction = null, loadedBytes = 0) }
            refreshStatus(storage)
        }
    }

    /** [sync] bzw. [logout] unabhängig vom Bildschirm: Beim Schließen der Einstellungen liefen sie sonst nicht zu Ende. */
    fun startSync(restore: Boolean = false) { scope.launch { sync(restore) } }

    fun startLogout() { scope.launch { logout() } }

    // --- intern ---

    private suspend fun finishLogin(result: AuthorizationResult): DriveConnect {
        val t = result.accessToken ?: return DriveConnect.Error("Google hat kein Zugriffstoken geliefert.")
        remember(t)
        val current = lock.withLock { ensureDrive(force = true) }!!
        val email = withContext(Dispatchers.IO) { runCatching { current.accountEmail() }.getOrNull() }.orEmpty()
        // Anderes Konto: sonst gälte alles als schon hochgeladen (siehe `reset_state`).
        val previous = prefs.driveEmail.first()
        // Auch bei unbekanntem Konto: Später ließe sich der Wechsel nicht mehr erkennen, das Backup bliebe unvollständig.
        if (previous.isNotEmpty() && email != previous) withContext(Dispatchers.IO) { current.resetState() }
        prefs.setDriveEmail(email)
        accountEmail = email
        prefs.setDriveConnected(true)
        _ui.update { it.copy(connected = true, needsLogin = false, email = email) }
        scope.launch { sync(); if (foreground) startInterval() }
        return DriveConnect.Done
    }

    private suspend fun ensureDrive(force: Boolean = false): DriveSync? {
        drive?.let { return it }
        if (!force && !prefs.driveConnected.first()) return null
        val store = storeAsync.await()
        return DriveSync(store.core, tokens).also {
            drive = it
            _ui.update { ui -> ui.copy(connected = true) }
        }
    }

    /**
     * Änderung im Kern: „Nach jeder Änderung“ stellt den Bündel-Timer (Regeln im Kern), ein neues
     * Intervall gilt sofort und nicht erst nach Ablauf des alten.
     */
    private fun onChanges(store: ImpalaStore, changes: Changes) {
        if (!foreground || drive == null) return
        if ((changes.settings || changes.everything) && intervalUsed != 0L &&
            store.core.driveSyncIntervalMs().toLong() != intervalUsed
        ) startInterval()
        val step = changeTimer.onChanges(System.currentTimeMillis().toDouble(), store.core.driveSyncAfterChange(), changes)
        when (step) {
            DriveChangeStep.Cancel -> changeJob?.cancel()
            DriveChangeStep.Ignore -> Unit
            is DriveChangeStep.Schedule -> scheduleChangeSync(step.delayMs.toLong())
        }
    }

    private fun scheduleChangeSync(firstDelayMs: Long) {
        changeJob?.cancel()
        changeJob = scope.launch {
            var wait: Long? = firstDelayMs
            while (wait != null) {
                delay(wait)
                val step = changeTimer.onTimer(System.currentTimeMillis().toDouble(), HeftActivity.isWriting(TYPING_IDLE_MS))
                wait = (step as? DriveTimerStep.Wait)?.delayMs?.toLong()
            }
            // Eigener Auftrag: Die nächste Änderung stellt nur den Timer neu und bricht keinen Sync ab.
            scope.launch {
                // Läuft schon einer, hat er die Änderung vielleicht nicht mehr gelesen: danach erneut.
                ui.first { !it.running }
                if (foreground && !ui.value.needsLogin) run(restore = false, storage = false, userInitiated = false)
            }
        }
    }

    private fun startInterval() {
        intervalJob?.cancel()
        intervalJob = scope.launch {
            while (isActive) {
                delay(intervalMs().also { intervalUsed = it })
                // Eigener Auftrag: Ein neues Intervall stellt nur den Timer neu und bricht keinen Sync ab.
                if (foreground) scope.launch { sync(userInitiated = false) }.join()
            }
        }
    }

    private fun emitNotice(text: String, isError: Boolean) {
        _ui.update { it.copy(noticeSeq = it.noticeSeq + 1, noticeText = text, noticeError = isError) }
    }

    private fun noticeFor(report: DriveReport, restore: Boolean): Pair<String, Boolean> {
        val base = when {
            restore && report.imported > 0uL -> {
                val changes = if (report.imported == 1uL) "1 Änderung" else "${report.imported} Änderungen"
                "Google Drive: $changes wiederhergestellt."
            }
            restore && report.filesDownloaded > 0uL -> {
                val files = if (report.filesDownloaded == 1uL) "1 Datei" else "${report.filesDownloaded} Dateien"
                "Google Drive: $files wiederhergestellt."
            }
            restore -> "Google Drive: keine Änderungen zum Wiederherstellen."
            report.imported > 0uL && (report.uploaded > 0uL || report.filesUploaded > 0uL) -> {
                val changes = if (report.imported == 1uL) "1 Änderung" else "${report.imported} Änderungen"
                "Google Drive: gesichert, $changes übernommen."
            }
            report.imported > 0uL -> {
                val changes = if (report.imported == 1uL) "1 Änderung" else "${report.imported} Änderungen"
                "Google Drive: $changes übernommen."
            }
            report.uploaded > 0uL || report.filesUploaded > 0uL -> "Google Drive: gesichert."
            report.filesDownloaded > 0uL -> {
                val files = if (report.filesDownloaded == 1uL) "1 Datei" else "${report.filesDownloaded} Dateien"
                "Google Drive: $files übernommen."
            }
            else -> "Google Drive: keine Änderungen."
        }
        val parts = mutableListOf(base)
        var isError = false
        if (report.conflicts > 0uL) {
            parts += if (report.conflicts == 1uL) "1 Konflikt." else "${report.conflicts} Konflikte."
        }
        report.clockWarningMinutes?.let { minutes ->
            parts += "Geräteuhr weicht $minutes Min ab — bitte Datum/Uhrzeit prüfen."
            isError = true
        }
        return parts.joinToString(" ") to isError
    }

    private suspend fun intervalMs(): Long {
        return storeAsync.await().write { it.driveSyncIntervalMs() }.toLong()
    }

    private suspend fun refreshStatus(withStorage: Boolean = true) {
        val current = drive ?: return
        val status = withContext(Dispatchers.IO) { runCatching { current.status() }.getOrNull() } ?: return
        val storage = if (withStorage) withContext(Dispatchers.IO) { runCatching { current.storageInfo() }.getOrNull() } else null
        _ui.update {
            it.copy(
                // `running` nicht übernehmen: Der Wert ist beim Schreiben schon veraltet (die
                // Speicherabfrage wartet hinter einem laufenden Sync) und hielt den Balken sonst fest.
                lastOk = status.lastOk,
                appBytes = storage?.appBytes ?: it.appBytes, usedBytes = storage?.usedBytes ?: it.usedBytes,
                limitBytes = storage?.limitBytes ?: it.limitBytes,
            )
        }
    }

    private fun remember(t: String) {
        token = t
        tokenAt = System.currentTimeMillis()
    }

    /** Still (ohne Fenster): gibt es keine bestehende Zustimmung, `null`. Läuft auf dem Drive-Thread. */
    private fun silentToken(): String? = runCatching {
        val result = Tasks.await(auth.authorize(request()), AUTH_TIMEOUT_S, TimeUnit.SECONDS)
        if (result.hasResolution()) null else result.accessToken?.also(::remember)
    }.getOrNull()

    private val tokens = object : DriveTokens {
        override fun accessToken(): String? {
            val t = token
            return if (t != null && System.currentTimeMillis() - tokenAt < TOKEN_MAX_AGE_MS) t else silentToken()
        }

        override fun renewToken(rejected: String): String? {
            runCatching { Tasks.await(auth.clearToken(ClearTokenRequest.builder().setToken(rejected).build()), AUTH_TIMEOUT_S, TimeUnit.SECONDS) }
            token = null
            return silentToken()
        }

        override fun tokenExpired() {
            token = null
            _ui.update { it.copy(needsLogin = true) }
        }
    }

    private val progress = object : DriveProgress {
        override fun onProgress(label: String, fraction: Double?) {
            _ui.update { it.copy(progress = label, fraction = fraction?.toFloat()) }
        }
    }

    private companion object {
        const val DRIVE_SCOPE = "https://www.googleapis.com/auth/drive.appdata"
        const val ACCOUNT_TYPE = "com.google"
        const val LOADED_TICK_MS = 1000L
        /** So lange nach dem letzten Strich gilt das Heft noch als „wird beschrieben“. */
        const val TYPING_IDLE_MS = 1500L
        const val AUTH_TIMEOUT_S = 30L
        /** Google-Tokens gelten eine Stunde; etwas früher still erneuern. */
        const val TOKEN_MAX_AGE_MS = 50 * 60 * 1000L
    }
}
