package org.impala67.app.editor

import android.os.SystemClock
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.diag.Profiler
import uniffi.impala_ffi.MdBlock
import uniffi.impala_ffi.MdBlockKind
import uniffi.impala_ffi.MdCommand
import uniffi.impala_ffi.MdEditSession
import uniffi.impala_ffi.MdEdit
import uniffi.impala_ffi.MdFocus
import uniffi.impala_ffi.PageDetail
import uniffi.impala_ffi.PageSummary
import uniffi.impala_ffi.blocksToMarkdown
import uniffi.impala_ffi.markdownToBlocks
import uniffi.impala_ffi.mdKeepIds

/** Was gerade bearbeitet wird: Text eines Blocks, Rohtext eines komplexen Blocks oder nur ausgewählt. */
internal enum class EditMode { Text, Raw, Select }

/** [nonce] ändert sich bei jeder neuen Aktivierung, damit das Feld neu aufgebaut wird und den Fokus holt. */
internal data class Active(val id: String, val mode: EditMode, val cursor: Int, val nonce: Int)

/** Kopfdaten der Seite (Icon, Brotkrumen, Rückverweise), getrennt vom Inhalt, damit Tippen sie nicht neu liest. */
internal data class PageHeaderData(
    val page: PageDetail?,
    val workspace: String,
    val ancestors: List<PageSummary>,
    val backlinks: List<PageSummary>,
)

/**
 * Zustand einer offenen Seite (web/editor.js): Blöcke aus dem Kern, Bearbeiten im Speicher, entprelltes
 * Speichern über `updatePage`. Tastenregeln und Verlauf hält der Kern ([MdEditSession]). Änderungen von
 * außen (Sync) erscheinen, wenn gerade nichts Ungespeichertes vorliegt und nicht getippt wird; bis dahin
 * führt der Kern sie beim Speichern mit dem Getippten zusammen.
 */
internal class EditorViewModel(internal val store: ImpalaStore, internal val pageId: String) : ViewModel() {
    var title by mutableStateOf(""); private set
    var blocks by mutableStateOf<List<MdBlock>>(emptyList()); private set
    var loaded by mutableStateOf(false); private set
    var missing by mutableStateOf(false); private set
    var active by mutableStateOf<Active?>(null); private set
    var canUndo by mutableStateOf(false); private set
    var canRedo by mutableStateOf(false); private set
    /** Offene Link-Abfrage (Strg+K); das Textfeld hat dabei keinen Fokus. */
    var linkPrompt by mutableStateOf<LinkPrompt?>(null)
    /** Auswahl im aktiven Textfeld (für Formate aus Tasten und Werkzeugleiste). */
    internal var selectionStart = 0; private set
    internal var selectionEnd = 0; private set
    /** Zuletzt gewählte Blockfarbe (Strg+Shift+H / „Farbe wiederholen“, Standard wie `lastColor` in web/editor.js). */
    internal var lastBlockColor: Pair<String?, Boolean> = "yellow" to true

    val header: StateFlow<PageHeaderData?> = store.query(viewModelScope, Touches.page(pageId)) { core ->
        val page = core.page(pageId)
        PageHeaderData(
            page,
            core.workspaces().firstOrNull { it.id == page?.summary?.workspaceId }?.name ?: "Privat",
            if (page == null) emptyList() else core.ancestorsOf(pageId),
            if (page == null) emptyList() else core.backlinks(pageId),
        )
    }

    /** Ziele für das „[[“-Menü (`STATE.activePages()`); erst beim ersten Öffnen gelesen. */
    val linkPages: StateFlow<List<PageSummary>?> by lazy { store.query(viewModelScope, Touches.pagesMeta) { it.recentPages(UInt.MAX_VALUE) } }

    /** Kern-Sitzung zu [blocks], angelegt bei der ersten Änderung; `null` = noch kein Verlauf. */
    private var editSession: MdEditSession? = null
    private var lastEdit = 0L
    private var nonce = 0
    internal var cursor = 0
        private set
    // Stände zählen hoch bei jeder Änderung; „ungespeichert“ heißt: der Stand ist noch nicht erfolgreich
    // geschrieben. Alles hier nur im Hauptthread lesen/schreiben.
    private var contentRev = 0
    private var titleRev = 0
    private var queuedContentRev = 0
    private var queuedTitleRev = 0
    private var savedContentRev = 0
    private var savedTitleRev = 0
    private val dirtyContent get() = contentRev != savedContentRev
    private val dirtyTitle get() = titleRev != savedTitleRev
    private var debounceJob: Job? = null
    /** Fehlschläge in Folge (für die begrenzte Wiederholung). */
    private var failures = 0
    /** Zuletzt mit dem Kern abgeglichener Stand (gespeichert oder von außen übernommen). */
    private var lastMarkdown = ""
    /** Ausgangsstand fürs Speichern (`savePage`); während eines Speicherns nur auf [writer] geändert. */
    @Volatile private var sourceMarkdown = ""
    private var lastTitle = ""

    init {
        viewModelScope.launch { header.filterNotNull().collect { applyRemote(it.page) } }
    }

    // funktion: editor.oeffnen
    private suspend fun applyRemote(page: PageDetail?) {
        if (page == null) { if (!loaded) missing = true; return }
        if (!loaded) {
            val content = page.content
            val parsed = withContext(Dispatchers.Default) {
                Profiler.measure("editor", "mount") { markdownToBlocks(content) }
            }
            if (!loaded) {
                title = page.summary.title; lastTitle = title
                blocks = parsed; lastMarkdown = content; sourceMarkdown = content
                loaded = true; missing = false
            }
        } else {
            if (!idle()) {
                // Nur die Tipp-Pause bzw. ein laufendes Speichern hält auf: später erneut prüfen, sonst
                // bliebe die Änderung unsichtbar (der Fluss meldet denselben Stand nicht noch einmal).
                // Ungespeichertes führt [save] mit ihr zusammen.
                if (!dirtyContent && !dirtyTitle && !rawDirty) recheckRemote()
                return
            }
            if (page.summary.title != lastTitle) { title = page.summary.title; lastTitle = title }
            if (page.content != lastMarkdown) {
                val content = page.content
                val shown = blocks
                // Unveränderte Blöcke behalten ihre IDs: das Eingabefeld des bearbeiteten Blocks bleibt.
                val parsed = withContext(Dispatchers.Default) { mdKeepIds(shown, markdownToBlocks(content)) }
                if (idle() && blocks === shown) {
                    blocks = parsed; lastMarkdown = content; sourceMarkdown = content
                    editSession = null; updateHistoryFlags()
                    if (active != null && blocks.none { it.id == active?.id }) active = null
                }
            }
        }
    }

    private fun idle() = !dirtyContent && !dirtyTitle && !rawDirty && SystemClock.uptimeMillis() - lastEdit > 1_500

    private var recheck: Job? = null

    private fun recheckRemote() {
        recheck?.cancel()
        recheck = viewModelScope.launch {
            delay(1_600)
            val page = withContext(Dispatchers.IO) { store.core.page(pageId) }
            applyRemote(page)
        }
    }

    // ---- Speichern ----

    fun onTitle(value: String) {
        if (value == title) return
        title = value; titleRev++; lastEdit = SystemClock.uptimeMillis(); scheduleSave()
    }

    private fun scheduleSave() {
        debounceJob?.cancel()
        debounceJob = viewModelScope.launch { delay(SAVE_DELAY_MS); save() }
    }

    /**
     * Schreibt den aktuellen Stand. Die Schreibvorgänge laufen im App-Bereich (überleben das Schließen
     * der Seite) und strikt nacheinander auf [writer], damit ein älterer Stand nie einen neueren
     * überholt. Erst nach Erfolg gilt ein Stand als gespeichert; bei einem Fehler bleibt er
     * ungespeichert (Sync überschreibt ihn dann nicht) und wird erneut versucht.
     */
    private fun save() {
        val cRev = contentRev
        val tRev = titleRev
        val snapshot = if (cRev != queuedContentRev) blocks else null
        val newTitle = if (tRev != queuedTitleRev) title else null
        if (snapshot == null && newTitle == null) return
        if (snapshot != null) queuedContentRev = cRev
        if (newTitle != null) queuedTitleRev = tRev
        store.scope.launch(Dispatchers.Main.immediate) {
            val result = withContext(writer) {
                runCatching {
                    val md = snapshot?.let { blocksToMarkdown(it) }
                    val merged = store.core.savePage(pageId, newTitle, md, sourceMarkdown)
                    if (md != null) sourceMarkdown = md
                    md to merged
                }
            }
            result.onSuccess { (md, merged) ->
                failures = 0
                if (md != null && cRev > savedContentRev) { savedContentRev = cRev; lastMarkdown = md }
                if (newTitle != null && tRev > savedTitleRev) { savedTitleRev = tRev; lastTitle = newTitle }
                // Mit einer fremden Änderung zusammengeführt: nach der Tipp-Pause anzeigen.
                if (merged) recheckRemote()
            }.onFailure { e ->
                Log.e("Impala67", "Seite $pageId nicht gespeichert", e)
                // Nicht Geschriebenes wieder als offen markieren, damit der nächste Versuch es mitnimmt.
                queuedContentRev = savedContentRev; queuedTitleRev = savedTitleRev
                // Begrenzt: Eine gelöschte Seite o. Ä. scheitert dauerhaft und soll nicht ewig weiterlaufen.
                if (++failures > MAX_RETRIES) return@onFailure
                // Im App-Bereich, damit der Versuch auch nach dem Schließen der Seite noch läuft.
                debounceJob?.cancel()
                debounceJob = store.scope.launch(Dispatchers.Main) { delay(RETRY_DELAY_MS); save() }
            }
        }
    }

    /** Sofort speichern (App im Hintergrund, Seite verlassen); blockiert den Hauptthread nicht. */
    fun flush() {
        // Offener Rohtext (Tabelle, Callout …) zuerst übernehmen: Er steht sonst nur im Eingabefeld und
        // wäre nach dem Beenden der App weg.
        rawDraft?.let { (id, base, text) -> commitRaw(id, base, text) }
        debounceJob?.cancel()
        save()
    }

    /** Wie [flush], wartet aber, bis alles im Kern steht (vor dem Export der Seite). */
    suspend fun flushAndWait() {
        flush()
        withContext(writer) {}
    }

    override fun onCleared() = flush()

    // ---- Verlauf ----

    internal fun mutate(structural: Boolean, change: (List<MdBlock>) -> List<MdBlock>) {
        // Vor dem Laden ist `blocks` leer: eine Änderung würde die Seite mit fast nichts überschreiben.
        if (!loaded) return
        val old = blocks
        val new = change(old)
        val patch = patchBetween(old, new) ?: return
        val core = session()
        // Passt der Stand nicht (dürfte nie vorkommen), gilt der der App.
        if (!core.splice(old.size.toUInt(), patch, !structural, now(), "")) core.replace(new, true)
        changed(new)
        lastEdit = SystemClock.uptimeMillis()
    }

    private fun session() = editSession ?: MdEditSession(blocks).also { editSession = it }

    private fun now() = SystemClock.uptimeMillis().toDouble()

    private fun changed(new: List<MdBlock>) {
        blocks = new
        contentRev++
        updateHistoryFlags()
        scheduleSave()
    }

    /**
     * Tastendruck oder Menübefehl nach den Regeln des Kerns (core/impala-markdown/src/ops.rs, gleich in
     * allen Versionen). `true`, wenn sich etwas geändert hat; [moveFocus] setzt den Caret passend.
     */
    internal fun run(command: MdCommand, moveFocus: Boolean = true): Boolean {
        val edit = execute(command) ?: return false
        if (moveFocus) edit.focus?.let(::moveCaret)
        dropLostActive()
        return edit.patch != null
    }

    /**
     * Menübefehl oder Kürzel: Was danach kein eigenes Textfeld hat (Formel, Tabelle, Callout …), öffnet sich
     * als Rohtext. Liefert den Ort des Carets.
     */
    internal fun runMenu(command: MdCommand): MdFocus? {
        val focus = execute(command)?.focus
        if (focus != null) {
            val id = when (focus) {
                is MdFocus.Text -> focus.id
                is MdFocus.End -> focus.id
                is MdFocus.Inside -> focus.id
                is MdFocus.Select -> focus.id
                is MdFocus.Summary -> focus.id
                is MdFocus.Open -> focus.id
            }
            val top = blocks.firstOrNull { listOf(it).containsDeep(id) }
            if (top != null && !top.isText()) activate(top.id, EditMode.Raw, 0) else moveCaret(focus)
        }
        dropLostActive()
        return focus
    }

    private fun execute(command: MdCommand): MdEdit? {
        if (!loaded) return null
        val edit = session().run(command, now())
        edit.patch?.let { changed(blocks.patched(it)); lastEdit = SystemClock.uptimeMillis() }
        return edit
    }

    private fun dropLostActive() {
        if (active?.let { a -> blocks.none { it.id == a.id } } == true) active = null
    }

    private fun moveCaret(focus: MdFocus) {
        when (focus) {
            is MdFocus.Text -> activate(focus.id, EditMode.Text, focus.offset.toInt())
            is MdFocus.End -> focusEndOf(focus.id)
            is MdFocus.Inside -> focusEndOf(focus.id)
            is MdFocus.Select -> activate(focus.id, EditMode.Select, 0)
            is MdFocus.Summary -> activate(focus.id, EditMode.Select, 0)
            is MdFocus.Open -> activate(focus.id, EditMode.Raw, 0)
        }
    }

    /** Ans Textende; Blöcke ohne eigenes Textfeld werden ausgewählt. */
    private fun focusEndOf(id: String) {
        val b = blocks.firstOrNull { it.id == id } ?: return
        if (b.isText()) activate(id, EditMode.Text, b.text().length) else activate(id, EditMode.Select, 0)
    }

    private fun updateHistoryFlags() {
        canUndo = editSession?.peek(false) != null
        canRedo = editSession?.peek(true) != null
    }

    fun undo() = step(redo = false)
    fun redo() = step(redo = true)

    private fun step(redo: Boolean) {
        // Getippter Rohtext wird zuerst ein eigener Schritt. Sonst nähme das Rückgängig eine ältere Änderung
        // zurück, und der neu aufgebaute Rohtext-Editor schriebe seinen Entwurf danach als neue Änderung.
        rawDraft?.let { (id, base, text) -> commitRaw(id, base, text) }
        val step = editSession?.step(redo, "") ?: return
        changed(blocks.patched(step.patch))
        lastEdit = 0
        active?.let { a -> if (blocks.none { it.id == a.id }) active = null else activate(a.id, a.mode, cursor) }
    }

    // ---- Auswahl und Fokus ----

    internal fun activate(id: String, mode: EditMode, at: Int) {
        cursor = at; selectionStart = at; selectionEnd = at
        active = Active(id, mode, at, ++nonce)
    }

    fun onCursor(position: Int, end: Int = position) { cursor = position; selectionStart = position; selectionEnd = end }

    /** Das Feld hat den Fokus verloren (Tastatur weg, anderer Block): nur wenn es noch das aktive ist. */
    fun blur(a: Active) { if (active == a) active = null }

    fun clearActive() { active = null }

    fun tap(block: MdBlock) {
        val k = block.kind
        when {
            block.isText() -> activate(block.id, EditMode.Text, block.text().length)
            k is MdBlockKind.Other || k is MdBlockKind.Math -> activate(block.id, EditMode.Raw, 0)
            else -> activate(block.id, EditMode.Select, 0)
        }
    }

    fun editRaw(block: MdBlock) = activate(block.id, EditMode.Raw, 0)

    /** Tipp unter den letzten Block: dort weiterschreiben. */
    fun focusEnd() {
        val last = blocks.lastOrNull()
        if (last != null && last.isText() && last.text().isEmpty()) {
            activate(last.id, EditMode.Text, 0)
        } else {
            val b = paragraph()
            mutate(true) { it + b }
            activate(b.id, EditMode.Text, 0)
        }
    }

    // ---- Bearbeiten ----

    fun setText(id: String, text: String) = mutate(false) { list -> list.map { if (it.id == id) it.withText(text) else it } }

    /** Tabellenzellen geändert; neue Zeilen/Spalten zählen als eigener Verlaufsschritt. */
    fun setTable(id: String, rows: List<List<String>>) {
        val old = (blocks.firstOrNull { it.id == id }?.kind as? MdBlockKind.Table)?.rows ?: return
        val structural = old.size != rows.size || old.firstOrNull()?.size != rows.firstOrNull()?.size
        mutate(structural) { list -> list.map { if (it.id == id) it.copy(kind = MdBlockKind.Table(rows)) else it } }
    }

    fun toggleTodo(id: String) = mutate(true) { list ->
        list.map { b ->
            val style = (b.kind as? MdBlockKind.ListItem)?.style
            if (b.id == id && style is uniffi.impala_ffi.MdListStyle.Todo) b.withChecked(!style.checked) else b
        }
    }

    fun setCodeLanguage(id: String, language: String) = mutate(true) { list ->
        list.mapDeep(id) { b -> (b.kind as? MdBlockKind.Code)?.let { b.copy(kind = it.copy(language = language)) } ?: b }
    }

    /** Toggle auf-/zuklappen; der Zustand wird mitgespeichert (editor.js: `b.open = !b.open`). */
    fun toggleOpen(id: String) = mutate(false) { list ->
        list.mapDeep(id) { b -> (b.kind as? MdBlockKind.Toggle)?.let { b.copy(kind = it.copy(open = !it.open)) } ?: b }
    }

    /**
     * Enter (oder eingefügte Zeilen): der Text des Blocks wird auf [lines] aufgeteilt; [tail] Zeichen der
     * letzten Zeile stehen hinter dem Caret.
     */
    fun split(id: String, lines: List<String>, tail: Int) = run(MdCommand.Split(id, lines, tail.coerceAtLeast(0).toUInt()))

    /** Rücktaste am Blockanfang. */
    fun backspaceAtStart(id: String) = run(MdCommand.Backspace(id))

    fun indent(id: String, delta: Int) {
        if (run(MdCommand.Indent(id, delta))) active?.let { activate(it.id, it.mode, cursor) }
    }

    fun convert(type: BlockType) {
        val a = active ?: return
        run(MdCommand.TurnInto(a.id, type.key), moveFocus = false)
        activate(a.id, EditMode.Text, cursor)
    }

    /** Titel fertig getippt (Enter): in den ersten Block springen. */
    fun focusFirst() {
        val first = blocks.firstOrNull()
        if (first == null) focusEnd() else tap(first)
    }

    fun deleteActive() {
        active?.let { run(MdCommand.Delete(it.id)) }
    }

    /** Offener Rohtext-Entwurf: Block-ID, Text beim Öffnen, aktueller Text. */
    private var rawDraft: Triple<String, String, String>? = null
    private val rawDirty get() = rawDraft?.let { it.second != it.third } == true

    /** Rohtext getippt: als Entwurf merken (Speichern beim Verlassen/im Hintergrund, Sync wartet). */
    fun draftRaw(id: String, base: String, text: String) {
        rawDraft = Triple(id, base, text)
        lastEdit = SystemClock.uptimeMillis()
    }

    /**
     * Rohtext eines komplexen Blocks ist fertig: wieder in Blöcke umwandeln (0, 1 oder mehrere). Nur wenn
     * er sich gegenüber [base] (Stand beim Öffnen) geändert hat – sonst überschriebe ein unberührter
     * Rohtext eine Änderung, die inzwischen über das Blockmenü kam (Farbe, Umwandeln).
     */
    fun commitRaw(id: String, base: String, markdown: String) {
        // Ohne Entwurf ist nichts offen: unberührt oder schon übernommen (Rückgängig, App im Hintergrund).
        if (rawDraft?.first != id) return
        rawDraft = null
        if (markdown == base) return
        val i = blocks.indexOfFirst { it.id == id }.takeIf { it >= 0 } ?: return
        val old = blocks[i]
        if (markdown == blocksToMarkdown(listOf(old))) return
        val parsed = markdownToBlocks(markdown).let { if (it.size == 1) listOf(it[0].copy(id = id)) else it }
        mutate(true) { list -> list.take(i) + parsed + list.drop(i + 1) }
    }

    /** Aktueller Markdown-Text eines Blocks für die Rohtext-Bearbeitung. */
    fun rawOf(block: MdBlock): String = blocksToMarkdown(listOf(block))

    private companion object {
        const val SAVE_DELAY_MS = 600L
        const val RETRY_DELAY_MS = 2_000L
        const val MAX_RETRIES = 5
        /** Ein Schreibweg für alle Editor-Seiten: Schreibvorgänge laufen in Aufrufreihenfolge. */
        val writer = Dispatchers.IO.limitedParallelism(1)
    }
}
