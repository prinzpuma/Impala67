package org.impala67.app.core

import kotlinx.coroutines.flow.catch
import android.util.Log
import kotlinx.coroutines.flow.Flow
import org.impala67.app.diag.Profiler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.firstOrNull
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import uniffi.impala_ffi.ChangeListener
import uniffi.impala_ffi.Changes
import uniffi.impala_ffi.ImpalaCore
import java.util.concurrent.atomic.AtomicInteger

/**
 * Dünne Schicht über dem Rust-Kern (wie `STATE` in web/state.js): Lesen über [query], Schreiben nur
 * über den Kern ([write]). Der Kern meldet jede Änderung – eigene wie fremde aus dem
 * Sync – als [Changes]; Abfragen lesen daraufhin neu. Keine Logik, die im Kern liegt, hier nachbauen.
 */
class ImpalaStore(val core: ImpalaCore, val scope: CoroutineScope) {
    // Unbegrenzt, damit tryEmit nie scheitert: ein fester Puffer verwarf bei einem Sync-Schwall
    // still Meldungen, und Ansichten blieben veraltet. Die Abnehmer sind schnell ([query] fasst zusammen).
    private val _changes = MutableSharedFlow<Changes>(extraBufferCapacity = Channel.UNLIMITED)
    private val writesSinceCheckpoint = AtomicInteger(0)

    /** Jede angewandte Änderung. Kommt aus beliebigen Threads an; der Rückruf kehrt sofort zurück. */
    val changes: SharedFlow<Changes> = _changes

    init {
        core.setChangeListener(object : ChangeListener {
            override fun onChanged(changes: Changes) {
                _changes.tryEmit(changes)
            }
        })
    }

    /**
     * Wert aus dem Kern, neu gelesen bei jeder Änderung, die [relevant] betrifft (`everything` immer).
     * Gelesen wird im Hintergrund; `null` bis zum ersten Ergebnis. Kommen während eines Lesens
     * weitere Änderungen, wird danach genau einmal neu gelesen (nicht einmal je Änderung).
     *
     * Die Abfrage lebt höchstens so lange wie [owner] (`viewModelScope`; in Composables [rememberQuery]).
     * Im App-Bereich bliebe sie samt letztem Ergebnis – etwa allen Strichen einer Heftseite – bis zum
     * Prozessende im Speicher.
     */
    fun <T> query(owner: CoroutineScope, relevant: (Changes) -> Boolean, read: (ImpalaCore) -> T): StateFlow<T?> =
        reads(relevant, read).stateIn(owner, SharingStarted.WhileSubscribed(5_000), null)

    /** Wie [query], aber ohne eigenen Zustand: liest nur, solange jemand sammelt (z. B. in `flatMapLatest`). */
    fun <T> reads(relevant: (Changes) -> Boolean, read: (ImpalaCore) -> T): Flow<T> =
        changes
            .filter { it.everything || relevant(it) }
            .map { }
            .onStart { emit(Unit) }
            .conflate()
            .map { Profiler.measure("core", "query") { read(core) } }
            // Ein Lesefehler beendet nur diese Abfrage, nicht die App.
            .catch { Log.e("Impala67", "Abfrage fehlgeschlagen", it) }
            .flowOn(Dispatchers.IO)

    /**
     * Datei (`img:…`, `file:…`) lesen und im Hintergrund mit [decode] umwandeln. Fehlt sie noch (der Sync lädt
     * Dateien erst nach den Seiten, die sie zeigen), wartet der Aufruf, bis sie da ist.
     */
    suspend fun <T : Any> awaitFile(id: String, decode: (ByteArray) -> T?): T? =
        reads({ id in it.files }) { it.file(id)?.bytes }
            .firstOrNull { it != null }
            ?.let { withContext(Dispatchers.IO) { decode(it) } }

    /** Schreibender Aufruf im Hintergrund (z. B. `store.write { it.markHomeArticleRead(id) }`). */
    suspend fun <T> write(block: (ImpalaCore) -> T): T = withContext(Dispatchers.IO) {
        val out = Profiler.measure("core", "write") { block(core) }
        if (writesSinceCheckpoint.incrementAndGet() >= CHECKPOINT_INTERVAL) {
            writesSinceCheckpoint.set(0)
            scope.launch(Dispatchers.IO) { runCatching { core.saveCheckpoint() } }
        }
        out
    }

    /** Einstellungen ändern (wie `STATE.dispatch("settingsSet", …)` in der PWA). */
    suspend fun updateSettings(patch: Map<String, Any?>) = write { it.updateSettings(JSONObject(patch).toString()) }

    /** Telemetrie-Eintrag (`TELE.log(kind, data)` in der PWA). */
    suspend fun logTelemetry(kind: String, data: Map<String, Any?>) =
        write { it.logTelemetry(kind, JSONObject(data).toString()) }

    private companion object {
        const val CHECKPOINT_INTERVAL = 300
    }
}

/** Gruppen von Änderungen für [ImpalaStore.query]. */
object Touches {
    val pages: (Changes) -> Boolean = { it.pagesAll || it.pages.isNotEmpty() || it.workspaces }
    /** Titel, Icon, Ort, Favorit, Archiv, neue/gelöschte Seiten – reine Inhaltsänderungen (Tippen im Editor, Heft-Striche) nicht. */
    val pagesMeta: (Changes) -> Boolean = { it.pagesAll || it.pagesMeta || it.workspaces }
    fun page(id: String): (Changes) -> Boolean = { it.pagesAll || it.pagesMeta || it.workspaces || id in it.pages }
    val cards: (Changes) -> Boolean = { it.cardsAll || it.cards.isNotEmpty() || it.decks || it.reviews }
    val learning: (Changes) -> Boolean = { it.learningSessions }
    val articles: (Changes) -> Boolean = { it.homeArticles }
    val settings: (Changes) -> Boolean = { it.settings }
    /** Was heute dran ist: hängt auch an Tagesportion und Stapel-Limits, und die liegen in den Einstellungen. */
    val study: (Changes) -> Boolean = { cards(it) || settings(it) }
    val chats: (Changes) -> Boolean = { it.chatsAll || it.chats.isNotEmpty() }
    /** Offene Tabs und Aufklapp-Zustand des Seitenbaums. */
    val ui: (Changes) -> Boolean = { it.ui }

    fun any(vararg groups: (Changes) -> Boolean): (Changes) -> Boolean = { c -> groups.any { it(c) } }
}
