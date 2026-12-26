package org.impala67.app.heft

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlin.math.min
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.diag.Profiler
import org.impala67.app.heft.ink.HeftIndexer
import org.impala67.app.heft.scan.ScannedPage
import org.impala67.app.heft.scan.insertScannedPages
import org.impala67.app.settings.DevicePrefs
import uniffi.impala_ffi.Changes
import uniffi.impala_ffi.HeftChange
import uniffi.impala_ffi.HeftEdit
import uniffi.impala_ffi.HeftEraseResult
import uniffi.impala_ffi.HeftPageData
import uniffi.impala_ffi.HeftShape
import uniffi.impala_ffi.HeftShapeGrip
import uniffi.impala_ffi.HeftSpot
import uniffi.impala_ffi.HeftStroke
import uniffi.impala_ffi.HeftText
import uniffi.impala_ffi.HeftUndoResult
import uniffi.impala_ffi.HeftUndoState
import uniffi.impala_ffi.ImpalaCore
import uniffi.impala_ffi.heftDragShape
import uniffi.impala_ffi.heftNewId

/**
 * Zustand eines geöffneten Hefts. Gelesen wird Seite für Seite (nur die sichtbaren), geschrieben
 * ausschließlich über den Kern (`heftApply`, `heftCommitStrokes`, …). Rückgängig/Wiederholen
 * liegen zentral im Rust-Kern (`heftUndo`, `heftRedo`, `heftUndoState`, `heftClearUndo`).
 */
class HeftViewModel(val store: ImpalaStore, val pageId: String, private val prefs: DevicePrefs, historyDir: File) : ViewModel() {
    private val touched: (Changes) -> Boolean = { pageId in it.hefte || pageId in it.closedPages }

    /** Erkennt die Handschrift einer Seite nach Strich-Änderungen und macht sie durchsuchbar. */
    private val indexer = HeftIndexer(store, viewModelScope, pageId)

    val title: StateFlow<String?> = store.query(viewModelScope, Touches.pagesMeta) { it.page(pageId)?.summary?.title }

    /** IDs der Heftseiten in Reihenfolge. */
    val pageIds: StateFlow<List<String>?> = store.query(viewModelScope, touched) { it.heftPageIds(pageId) }

    /** Höhe je Seite (gleiche Reihenfolge wie [pageIds]) fürs Layout, ohne jede Seite zu lesen. */
    val pageHeights: StateFlow<Map<String, Float>?> = store.query(viewModelScope, touched) { core ->
        core.heftPageIds(pageId).zip(core.heftPageHeights(pageId)) { id, h -> id to h.toFloat() }.toMap()
    }

    private val pages = HashMap<String, StateFlow<HeftPageData?>>()

    /** Eine Heftseite zum Zeichnen; liest bei jeder Änderung des Hefts neu, solange sie sichtbar ist. */
    // funktion: heft.oeffnen
    fun page(heftPageId: String): StateFlow<HeftPageData?> = pages.getOrPut(heftPageId) {
        store.query(viewModelScope, touched) { core ->
            Profiler.measure("heft", "load") { runCatching { core.heftPage(pageId, heftPageId) }.getOrNull() }
        }
    }

    var tools by mutableStateOf(HeftTools())
        private set
    private var toolsModified = false

    var canUndo by mutableStateOf(false)
        private set
    var canRedo by mutableStateOf(false)
        private set
    /** Liegt etwas in der gemeinsamen Heft-Zwischenablage des Kerns? */
    var hasClipboard by mutableStateOf(false)
        private set
    /** Erhöht sich bei Undo/Redo/Wiederherstellen/Fehler, damit `HeftPageView` unbestätigte Striche abräumt. */
    var overlayResetRev by mutableStateOf(0)
        private set

    private val _messages = MutableSharedFlow<String>(extraBufferCapacity = 4)

    /** Kurze Meldungen für die Snackbar (z. B. „Die letzte Seite lässt sich nicht löschen“). */
    val messages: SharedFlow<String> = _messages

    private val writes = Mutex()
    private val strokeBatch = ArrayList<HeftChange.AddStroke>()
    private var batchJob: Job? = null

    // ---- Werkzeuge (heft.js: tool, color, size, pens, penSlot) ----

    /** Zweiter Tipp auf das aktive Werkzeug klappt die Optionen auf bzw. zu (wie PWA `heft-actions.js`). */
    fun selectTool(tool: HeftTool, slot: Int = tools.penSlot) {
        toolsModified = true
        heldTool = null
        val same = tools.tool == tool && (tool != HeftTool.PEN || tools.penSlot == slot)
        // Erster Tipp auf Stift/Marker wählt nur aus (Optionen zu), zweiter Tipp klappt Optionen auf/zu;
        // Radierer öffnet beim ersten Tipp seine Optionen; Lasso/Laser haben keine.
        val expanded = when {
            !tool.hasOptions -> false
            same -> !tools.expanded
            tool == HeftTool.ERASER -> true
            else -> false
        }
        // Ein Stift-Favorit setzt Farbe und Dicke (heft.js `hepen`); der Marker übernimmt sie.
        tools = if (tool == HeftTool.PEN) tools.copy(tool = tool, penSlot = slot, color = tools.pens[slot].color, size = tools.pens[slot].size, expanded = expanded)
        else tools.copy(tool = tool, expanded = expanded)
        if (tool != HeftTool.LASSO) lasso = null
        closeText(commit = true)
        objSel = null
        saveTools()
    }

    fun collapseOptions() {
        if (tools.expanded) tools = tools.copy(expanded = false)
    }

    /** Leiste ein- bzw. ausklappen (Chevron; eingeklappt bleibt nur ein Farbpunkt). */
    fun toggleCollapsed() {
        toolsModified = true
        tools = tools.copy(collapsed = !tools.collapsed, expanded = false)
        saveTools()
    }

    /** Werkzeug vor dem Halten des Radierers (heft.js `holdTool`). */
    private var heldTool: HeftTool? = null

    /** Radierer-Knopf gehalten: vorübergehend radieren, beim Loslassen zurück zum vorigen Werkzeug. */
    fun holdEraser(on: Boolean) {
        if (on) {
            if (heldTool != null) return
            heldTool = tools.tool
            lasso = null
            closeText(commit = true)
            objSel = null
            tools = tools.copy(tool = HeftTool.ERASER, expanded = false)
        } else {
            val back = heldTool ?: return
            heldTool = null
            tools = tools.copy(tool = back)
        }
    }

    /** Gerade wird geschrieben: die Leisten treten zurück (heft.js `setWriting`, 700 ms Nachlauf). */
    var writing by mutableStateOf(false)
        private set
    private var writingOff: Job? = null

    @JvmName("updateWriting")
    fun setWriting(on: Boolean) {
        writingOff?.cancel()
        if (on) { HeftActivity.noteWrite(); writing = true; return }
        if (!writing) return
        writingOff = viewModelScope.launch { delay(700); writing = false }
    }

    /** heft.js `hecolor`: Radierer/Lasso wechseln dabei zum Stift; der Stift merkt sich die Farbe im Favoriten. */
    fun setColor(css: String) {
        toolsModified = true
        val t = if (!tools.tool.writes) tools.copy(tool = HeftTool.PEN, size = tools.pens[tools.penSlot].size, expanded = true) else tools
        if (t.tool == HeftTool.PEN) lasso = null
        tools = t.copy(color = css).syncPen()
        saveTools()
    }

    fun setSize(size: Double) {
        toolsModified = true
        tools = when (tools.tool) {
            HeftTool.ERASER -> tools.copy(eraserSize = size)
            HeftTool.PEN, HeftTool.MARKER -> tools.copy(size = size).syncPen()
            HeftTool.LASSO, HeftTool.LASER -> tools
        }
        saveTools()
    }

    // funktion: heft.radierer-modus
    fun setEraserMode(mode: String) {
        toolsModified = true
        tools = tools.copy(eraserMode = if (mode == "stroke") "stroke" else "precise")
        saveTools()
    }

    fun toggleOnlyPen() {
        toolsModified = true
        tools = tools.copy(onlyPen = !tools.onlyPen)
        saveTools()
    }

    private fun HeftTools.syncPen() =
        if (tool != HeftTool.PEN) this else copy(pens = pens.mapIndexed { i, p -> if (i == penSlot) PenSlot(color, size) else p })

    private fun saveTools() {
        val t = tools
        viewModelScope.launch { prefs.setHeftTools(t.toJson()) }
    }

    // ---- Schreiben ----

    /** Fertigen Strich gesammelt speichern (350 ms Bündel); Punkte im Kernformat `[x, y, druck, …]`. */
    fun addStroke(heftPageId: String, tool: String, color: String, size: Double, points: List<Float>, id: String) {
        HeftActivity.noteWrite()
        queueStroke(HeftChange.AddStroke(heftPageId, HeftStroke(id, tool, color, size, points, null)))
    }

    /** Gehaltene und erkannte Form (Linie, Rechteck, Dreieck, Pfeil, Ellipse) als Strich `shape` speichern. */
    fun addShape(heftPageId: String, color: String, size: Double, shape: HeftShape, id: String) {
        HeftActivity.noteWrite()
        queueStroke(HeftChange.AddStroke(heftPageId, HeftStroke(id, "shape", color, size, emptyList(), shape)))
    }

    fun removeStrokes(heftPageId: String, ids: List<String>) {
        if (ids.isNotEmpty()) {
            HeftActivity.noteWrite()
            edit { HeftChange.RemoveStrokes(heftPageId, ids) }
            indexer.schedule(heftPageId)
        }
    }

    /** Offene Striche aus dem 350-ms-Puffer sofort schreiben (z. B. beim Weglegen der App). */
    fun flushStrokes() {
        // Offenes Textfeld gehört dazu: Beendet das System die App im Hintergrund, wäre der Text weg.
        closeText(commit = true)
        val pending = takeStrokeBatch() ?: return
        commitBatchAsync(pending, scheduleOcr = true)
    }

    override fun onCleared() {
        closeText(commit = true)
        val pending = takeStrokeBatch()
        indexer.close()
        store.scope.launch {
            writes.withLock {
                commitBatchLocked(pending, scheduleOcr = false, updateUndo = false)
            }
        }
        super.onCleared()
    }

    /**
     * Ergebnis einer Radier-Geste (`HeftEraseGesture.net`) als *ein* Event und ein Rückgängig-Schritt:
     * Originale weg, Reste (präziser Radierer) dazu – noch offene Striche schreibt `write` vorher.
     */
    fun commitErase(heftPageId: String, net: HeftEraseResult) {
        if (net.removed.isEmpty() && net.added.isEmpty()) return
        HeftActivity.noteWrite()
        val changes = buildList {
            if (net.removed.isNotEmpty()) add(HeftChange.RemoveStrokes(heftPageId, net.removed))
            net.added.forEach { add(HeftChange.AddStroke(heftPageId, it)) }
        }
        write(failed = { overlayResetRev++ }) { it.heftApply(pageId, changes) }
        indexer.schedule(heftPageId)
    }

    /** Neue Seite nach Position `at` (`null`: hinten). */
    fun addPage(at: Int?, paper: Paper): String {
        val id = heftNewId()
        edit { HeftChange.AddPage(at?.toUInt(), id, paper.id) }
        return id
    }

    /** Gescannte Seiten ab Position [at] als Heftseiten einfügen; liefert die erste neue Seiten-ID. */
    suspend fun addScanned(at: Int, scans: List<ScannedPage>): String? {
        val pending = takeStrokeBatch()
        return writes.withLock {
            commitBatchLocked(pending, updateUndo = false)
            val id = runCatching { store.write { it.insertScannedPages(pageId, at, scans) } }
                .onSuccess { changed() }
                .onFailure { _messages.tryEmit(it.message ?: "Scan nicht eingefügt") }
                .getOrNull()
            syncUndoNow()
            id
        }
    }

    // ---- Verlauf (heft-storage.js: lokale Stände, nicht synchronisiert) ----

    private val history = HeftHistory(File(historyDir, pageId))

    /** Läuft schon ein Sichern? Bei großen Heften dauert es länger als die Pause zwischen zwei Strichen. */
    private var backingUp = false

    /** Nach jeder Änderung: höchstens alle 10 Minuten ein Stand. */
    fun changed() {
        if (backingUp) return
        backingUp = true
        viewModelScope.launch {
            try {
                if (withContext(Dispatchers.IO) { history.due() }) runCatching { backupNow() }
            } finally {
                backingUp = false
            }
        }
    }

    /** Stände der letzten 24 Stunden, neueste zuerst (räumt Abgelaufenes auf). */
    suspend fun snapshots(): List<HeftSnap> = withContext(Dispatchers.IO) { history.prune() }

    /** Aktuellen Stand sofort sichern (vor dem Löschen von Seiten und vor dem Wiederherstellen). */
    private suspend fun backupNow() {
        val json = store.write { it.heftSnapshot(pageId) }
        withContext(Dispatchers.IO) { history.write(json); history.prune() }
    }

    /** Stand wiederherstellen: aktueller Stand kommt vorher in den Verlauf; Rückgängig geht auch. */
    fun restore(snap: HeftSnap) {
        lasso = null
        objSel = null
        val pending = takeStrokeBatch()
        persist {
            writes.withLock {
                commitBatchLocked(pending, updateUndo = false)
                runCatching {
                    val json = withContext(Dispatchers.IO) { snap.file.readText() }
                    backupNow()
                    store.write { it.heftRestore(pageId, json) }
                }.onSuccess { record(it); overlayResetRev++; _messages.tryEmit("Heft-Stand wiederhergestellt") }
                    .onFailure { _messages.tryEmit("Wiederherstellen fehlgeschlagen: " + (it.message ?: "Stand fehlt oder ist beschädigt")) }
                syncUndoNow()
            }
        }
    }

    /** Kurze Meldung in der Snackbar. */
    fun message(text: String) { _messages.tryEmit(text) }

    fun removePage(heftPageId: String) {
        if (lasso?.heftPageId == heftPageId) lasso = null
        if (objSel?.heftPageId == heftPageId) objSel = null
        edit { HeftChange.RemovePage(heftPageId) }
    }

    /**
     * Mehrere Seiten als *ein* Event und ein Rückgängig-Schritt löschen. Der Kern prüft „letzte Seite
     * bleibt“ gegen den gesamten Stapel.
     */
    fun removePages(heftPageIds: List<String>) {
        if (heftPageIds.isEmpty()) return
        val removed = heftPageIds.toHashSet()
        if (lasso?.heftPageId in removed) lasso = null
        if (objSel?.heftPageId in removed) objSel = null
        val pending = takeStrokeBatch()
        persist {
            writes.withLock {
                commitBatchLocked(pending, updateUndo = false)
                // Wie die PWA vorher sichern: Gelöschtes ist über den Verlauf wiederherstellbar.
                runCatching { backupNow() }
                val changes = heftPageIds.map { HeftChange.RemovePage(it) }
                runCatching { store.write { it.heftApply(pageId, changes) } }
                    .onSuccess { record(it) }
                    .onFailure { _messages.tryEmit(it.message ?: "Änderung nicht möglich") }
                syncUndoNow()
            }
        }
    }

    /** Papier der letzten Seite; eine neue Seite am Ende übernimmt es (wie `addPageAtEnd` in der PWA). */
    suspend fun lastPaper(): Paper = Paper.of(
        store.write { core -> core.heftPageIds(pageId).lastOrNull()?.let { runCatching { core.heftPage(pageId, it).paper }.getOrNull() } }.orEmpty(),
    )

    fun setPaper(heftPageId: String, paper: Paper) = edit { HeftChange.SetPaper(heftPageId, paper.id) }

    /** Seite an Position [to] schieben (Seitenübersicht, Griff ⠿). */
    fun movePage(heftPageId: String, to: Int) {
        lasso = null
        write { it.heftMovePage(pageId, heftPageId, to.toUInt()) }
    }

    // ---- Lasso (heft-lasso.js; Geometrie im Kern) ----

    /** Aktuelle Lasso-Auswahl (höchstens eine, auf einer Seite). */
    var lasso by mutableStateOf<LassoSel?>(null)
        private set

    fun clearLasso() { lasso = null }

    /** Fingertipp neben die Auswahl: Lasso beenden, zurück zum aktiven Stift-Favoriten. */
    fun dismissLasso() {
        toolsModified = true
        lasso = null
        val pen = tools.pens[tools.penSlot]
        tools = tools.copy(tool = HeftTool.PEN, color = pen.color, size = pen.size, expanded = false)
        saveTools()
    }

    /** Striche, Bilder und Textfelder im Lasso-Polygon (`[x, y, …]`) auswählen. */
    fun lassoSelect(heftPageId: String, polygon: List<Float>) {
        val pending = takeStrokeBatch()
        viewModelScope.launch {
            val hit = writes.withLock {
                commitBatchLocked(pending)
                store.write { runCatching { it.heftSelectLasso(pageId, heftPageId, polygon) }.getOrNull() }
            }
            lasso = hit?.bounds?.let { b ->
                LassoSel(heftPageId, hit.selection.strokes, b, hit.selection.images, hit.selection.texts).takeIf { it.hasItems }
            }
        }
    }

    /** Beginn einer Geste auf der Auswahl: merkt sich die Striche, die die Vorschau verschiebt. */
    fun lassoGrab() {
        val sel = lasso ?: return
        val want = sel.ids.toHashSet()
        val marks = page(sel.heftPageId).value?.strokes.orEmpty().filter { it.id in want }.associate { it.id to it.mark() }
        lasso = sel.copy(drag = LassoDrag(sel.bounds, marks))
    }

    /** Vorschau während der Geste (nur Anzeige, schreibt nichts). */
    fun lassoPreview(change: (LassoDrag) -> LassoDrag) {
        val sel = lasso ?: return
        val drag = sel.drag ?: return
        lasso = sel.copy(drag = change(drag))
    }

    /** Geste fertig: ein Event (Verschieben, Skalieren oder Drehen), ein Rückgängig-Schritt. */
    fun lassoRelease() {
        val sel = lasso ?: return
        val drag = sel.drag ?: return
        if (drag.isIdentity) { lasso = sel.copy(drag = null); return }
        val failed = {
            if (lasso?.heftPageId == sel.heftPageId && lasso?.ids == sel.ids && lasso?.imageIds == sel.imageIds && lasso?.textIds == sel.textIds) {
                lasso = lasso?.copy(drag = null)
            }
        }
        write(after = { refreshLasso(sel, drag) }, failed = failed) { core ->
            when {
                drag.angleRad != 0f -> core.heftRotateLasso(
                    pageId, sel.heftPageId, sel.selection,
                    drag.cx.toDouble(), drag.cy.toDouble(), drag.angleRad.toDouble(),
                )
                drag.factor != 1f -> core.heftScaleLasso(
                    pageId, sel.heftPageId, sel.selection,
                    drag.ax.toDouble(), drag.ay.toDouble(), drag.factor.toDouble(),
                )
                else -> core.heftMoveLasso(
                    pageId, sel.heftPageId, sel.selection,
                    drag.dx.toDouble(), drag.dy.toDouble(),
                )
            }
        }
        indexer.schedule(sel.heftPageId)
    }

    /** Gemischte Lasso-Auswahl in die Zwischenablage des Kerns kopieren. */
    fun lassoCopy() {
        val sel = lasso ?: return
        val pending = takeStrokeBatch()
        viewModelScope.launch {
            val copied = writes.withLock {
                commitBatchLocked(pending, updateUndo = false)
                val ok = runCatching { store.write { it.heftCopyLasso(pageId, sel.heftPageId, sel.selection) } }
                    .onFailure { _messages.tryEmit(it.message ?: "Kopieren nicht möglich") }
                    .getOrDefault(false)
                syncClipboardNow()
                syncUndoNow()
                ok
            }
            if (copied) _messages.tryEmit("Auswahl kopiert")
        }
    }

    /** Gemischte Lasso-Auswahl zuerst vollständig kopieren und dann in einem Undo-Schritt löschen. */
    fun lassoCut() {
        val sel = lasso ?: return
        val pending = takeStrokeBatch()
        persist {
            val cut = writes.withLock {
                commitBatchLocked(pending, updateUndo = false)
                val ok = runCatching { store.write { it.heftCutLasso(pageId, sel.heftPageId, sel.selection) } }
                    .onFailure { _messages.tryEmit(it.message ?: "Ausschneiden nicht möglich") }
                    .getOrDefault(false)
                syncClipboardNow()
                syncUndoNow()
                ok
            }
            if (cut) {
                if (lasso?.heftPageId == sel.heftPageId && lasso?.ids == sel.ids && lasso?.imageIds == sel.imageIds && lasso?.textIds == sel.textIds) {
                    lasso = null
                }
                changed()
                indexer.schedule(sel.heftPageId)
                _messages.tryEmit("Auswahl ausgeschnitten")
            }
        }
    }

    /** Inhalt der Zwischenablage auf [heftPageId] einfügen; die Auswahl wandert auf die Kopien. */
    fun lassoPaste(heftPageId: String, cx: Double? = null, cy: Double? = null) {
        val pending = takeStrokeBatch()
        persist {
            val next = writes.withLock {
                commitBatchLocked(pending, updateUndo = false)
                val res = runCatching { store.write { it.heftPasteLasso(pageId, heftPageId, cx, cy) } }
                    .onFailure { _messages.tryEmit(it.message ?: "Einfügen nicht möglich") }
                    .getOrNull()
                syncClipboardNow()
                syncUndoNow()
                res
            }
            if (next != null) {
                val sel = next.bounds?.let { b ->
                    LassoSel(heftPageId, next.selection.strokes, b, next.selection.images, next.selection.texts).takeIf { it.hasItems }
                }
                lasso = sel
                if (sel != null) {
                    objSel = null
                    if (tools.tool != HeftTool.LASSO) {
                        tools = tools.copy(tool = HeftTool.LASSO, expanded = false)
                    }
                }
                changed()
                indexer.schedule(heftPageId)
            }
        }
    }

    /** Farbe aller gewählten Striche und Textfelder in einem Undo-Schritt ändern. */
    fun lassoRecolor(color: String) {
        val sel = lasso ?: return
        if (sel.ids.isEmpty() && sel.textIds.isEmpty()) return
        write { it.heftRecolorLasso(pageId, sel.heftPageId, sel.selection, color) }
    }

    /** Kopien 28 Einheiten versetzt; die Auswahl wandert auf die Kopien. */
    fun lassoDuplicate() {
        val sel = lasso ?: return
        val pending = takeStrokeBatch()
        persist {
            val next = writes.withLock {
                commitBatchLocked(pending, updateUndo = false)
                val res = store.write {
                    runCatching { it.heftDuplicateLasso(pageId, sel.heftPageId, sel.selection) }.getOrNull()
                }
                syncUndoNow()
                res
            }
            if (next != null) {
                lasso = next.bounds?.let { b ->
                    LassoSel(sel.heftPageId, next.selection.strokes, b, next.selection.images, next.selection.texts).takeIf { it.hasItems }
                }
                changed()
                indexer.schedule(sel.heftPageId)
            }
        }
    }

    fun lassoDelete() {
        val sel = lasso ?: return
        lasso = null
        write { it.heftDeleteLasso(pageId, sel.heftPageId, sel.selection) }
        indexer.schedule(sel.heftPageId)
    }

    /** Neue Grenzen aus dem Kern; die Vorschau bleibt, bis die Seite die neue Fassung zeigt. */
    private suspend fun refreshLasso(sel: LassoSel, drag: LassoDrag) {
        val bounds = store.write {
            runCatching { it.heftLassoBounds(pageId, sel.heftPageId, sel.selection) }.getOrNull()
        } ?: run {
            if (lasso?.heftPageId == sel.heftPageId && lasso?.ids == sel.ids && lasso?.imageIds == sel.imageIds && lasso?.textIds == sel.textIds) {
                lasso = lasso?.copy(drag = null)
            }
            return
        }
        if (lasso?.heftPageId == sel.heftPageId && lasso?.ids == sel.ids && lasso?.imageIds == sel.imageIds && lasso?.textIds == sel.textIds) {
            lasso = sel.copy(bounds = bounds, drag = drag.copy(live = false))
        }
    }

    // ---- Bilder und Textfelder (heft.js `sel`, `openTextEditor`, heft-import.js `insertImageFile`) ----

    /** Ausgewähltes Bild oder Textfeld (Werkzeug „Auswahl“). */
    var objSel by mutableStateOf<ObjSel?>(null)
        private set

    /** Offenes Textfeld; [textDraft] ist sein Text, solange geschrieben wird. */
    var textEdit by mutableStateOf<TextEdit?>(null)
        private set
    var textDraft by mutableStateOf("")
        private set

    fun selectObject(heftPageId: String, kind: ObjKind, id: String) { objSel = ObjSel(heftPageId, kind, id) }

    fun clearObject() { objSel = null }

    /** Vorschau des Rahmens während der Geste (nur Anzeige). */
    fun objectPreview(frame: ObjFrame, dragging: Boolean) { objSel = objSel?.copy(live = frame, dragging = dragging) }

    /** Geste fertig: neuer Rahmen als ein Event; die Vorschau bleibt, bis die Seite ihn zeigt. */
    fun objectRelease(orig: ObjFrame) {
        val sel = objSel ?: return
        val f = sel.live
        if (f == null || f == orig) { objSel = sel.copy(live = null, dragging = false); return }
        objSel = sel.copy(dragging = false)
        val failed = { if (objSel?.id == sel.id) objSel = objSel?.copy(live = null) }
        when (sel.kind) {
            ObjKind.IMAGE -> write(failed = failed) { it.heftSetImageFrame(pageId, sel.heftPageId, sel.id, f.x, f.y, f.w, f.h) }
            ObjKind.SHAPE -> Unit
            ObjKind.TEXT -> {
                val t = page(sel.heftPageId).value?.texts?.find { it.id == sel.id } ?: return failed()
                val moved = t.copy(x = f.x, y = f.y, w = f.w)
                write(failed = failed) { it.heftApply(pageId, listOf(HeftChange.SetText(sel.heftPageId, moved.copy(h = heftTextHeight(moved).toDouble())))) }
            }
        }
    }

    /** Die Seite zeigt den gespeicherten Rahmen: Vorschau weg (kein Zurückspringen dazwischen). */
    fun objectSettled(data: HeftPageData) {
        if (objSel?.kind == ObjKind.SHAPE) {
            // Die Vorschau einer Form räumt [shapeSettled] weg, sobald sie in der Strich-Ebene liegt.
            val s = objSel?.takeIf { it.heftPageId == data.id } ?: return
            if (data.strokes.none { it.id == s.id && it.shape != null }) objSel = null
            return
        }
        val sel = objSel?.takeIf { it.heftPageId == data.id && !it.dragging } ?: return
        val f = sel.live ?: return
        val stored = when (sel.kind) {
            ObjKind.IMAGE -> data.images.find { it.id == sel.id }?.frame()
            ObjKind.TEXT -> data.texts.find { it.id == sel.id }?.frame()
            ObjKind.SHAPE -> null
        }
        if (stored == null) objSel = null
        else if (stored.x == f.x && stored.y == f.y && stored.w == f.w) objSel = sel.copy(live = null)
    }

    /** Roter Knopf am ausgewählten Bild bzw. Textfeld. */
    fun removeObject() {
        val sel = objSel ?: return
        objSel = null
        edit {
            when (sel.kind) {
                ObjKind.IMAGE -> HeftChange.RemoveImages(sel.heftPageId, listOf(sel.id))
                ObjKind.TEXT -> HeftChange.RemoveTexts(sel.heftPageId, listOf(sel.id))
                ObjKind.SHAPE -> HeftChange.RemoveStrokes(sel.heftPageId, listOf(sel.id))
            }
        }
        if (sel.kind == ObjKind.SHAPE) indexer.schedule(sel.heftPageId)
    }

    // ---- Gezeichnete Formen (PWA heft-shape.js; HeftShapeEdit.kt) ----

    /** Form während der Geste (nur Anzeige). */
    fun shapePreview(shape: HeftShape) { objSel = objSel?.copy(shape = shape, dragging = true) }

    private fun shapeStroke(sel: ObjSel) = page(sel.heftPageId).value?.strokes?.find { it.id == sel.id && it.shape != null }

    /** Geste fertig: neue Form als ein Event, ein Rückgängig-Schritt. */
    fun shapeRelease() {
        val sel = objSel?.takeIf { it.kind == ObjKind.SHAPE } ?: return
        val stroke = shapeStroke(sel)
        val shape = sel.shape
        if (stroke == null || shape == null || shape == stroke.shape) { objSel = sel.copy(shape = null, dragging = false); return }
        objSel = sel.copy(dragging = false)
        val failed = { if (objSel?.id == sel.id && objSel?.dragging == false) objSel = objSel?.copy(shape = null) }
        write(failed = failed) { it.heftSetStrokes(pageId, sel.heftPageId, listOf(stroke.copy(shape = shape, points = shapePoints(shape)))) }
        indexer.schedule(sel.heftPageId)
    }

    /** Die Strich-Ebene zeigt die gespeicherte Form: Vorschau weg. */
    fun shapeSettled(heftPageId: String, shape: HeftShape) {
        val sel = objSel?.takeIf { it.kind == ObjKind.SHAPE && it.heftPageId == heftPageId && !it.dragging } ?: return
        if (sel.shape == shape) objSel = sel.copy(shape = null)
    }

    /** Kopie 28 Einheiten versetzt (wie beim Lasso); die Auswahl wandert auf sie. */
    fun shapeDuplicate() {
        val sel = objSel?.takeIf { it.kind == ObjKind.SHAPE } ?: return
        val stroke = shapeStroke(sel) ?: return
        val pageH = page(sel.heftPageId).value?.height ?: return
        val shape = (sel.shape ?: stroke.shape)?.let { heftDragShape(it, HeftShapeGrip.Body, HeftSpot(0.0, 0.0), HeftSpot(28.0, 28.0), 0.0, pageH) } ?: return
        val copy = stroke.copy(id = heftNewId(), shape = shape, points = shapePoints(shape))
        write(after = { if (objSel?.id == sel.id) objSel = ObjSel(sel.heftPageId, ObjKind.SHAPE, copy.id) }) {
            it.heftApply(pageId, listOf(HeftChange.AddStroke(sel.heftPageId, copy)))
        }
        indexer.schedule(sel.heftPageId)
    }

    /** „Text schreiben“: neues Feld unter dem Inhalt der Seite, Werkzeug Auswahl. */
    fun startText(heftPageId: String) {
        val pg = page(heftPageId).value
        val y = min((pg?.let(::contentBottom) ?: 40.0) + 30, (pg?.height ?: HeftPage.HEIGHT.toDouble()) - 160.0)
        newText(heftPageId, 80.0, y)
    }

    fun newText(heftPageId: String, x: Double, y: Double) = openText(TextEdit(heftPageId, x, y, null))

    fun editText(heftPageId: String, text: HeftText) = openText(TextEdit(heftPageId, text.x, text.y, text))

    private fun openText(edit: TextEdit) {
        closeText(commit = true)
        lasso = null
        tools = tools.copy(expanded = false)
        textDraft = edit.text?.text.orEmpty()
        textEdit = edit
    }

    fun updateDraft(text: String) { textDraft = text }

    /**
     * Textfeld schließen (heft.js `closeTextEditor`): geänderter Text ersetzt, geleerter löscht, neuer
     * Text wird ein Feld in der aktuellen Farbe und ist danach ausgewählt.
     */
    fun closeText(commit: Boolean) {
        val ed = textEdit ?: return
        textEdit = null
        val body = textDraft.trimEnd()
        textDraft = ""
        if (!commit) return
        // Per ID: Ein Sync während des Tippens kann die Seite neu geliefert haben.
        val cur = ed.text?.let { t -> page(ed.heftPageId).value?.texts?.find { it.id == t.id } }
        when {
            cur != null && body.isBlank() -> {
                if (objSel?.id == cur.id) objSel = null
                edit { HeftChange.RemoveTexts(ed.heftPageId, listOf(cur.id)) }
            }
            cur != null && body != cur.text -> {
                val t = cur.copy(text = body)
                edit { HeftChange.SetText(ed.heftPageId, t.copy(h = heftTextHeight(t).toDouble())) }
            }
            cur == null && ed.text == null && body.isNotBlank() -> {
                val t = HeftText(heftNewId(), body, ed.x, ed.y, newTextWidth(ed.x), null, tools.color, 30.0)
                edit { HeftChange.AddText(ed.heftPageId, t.copy(h = heftTextHeight(t).toDouble())) }
                objSel = ObjSel(ed.heftPageId, ObjKind.TEXT, t.id)
            }
        }
    }

    /** Bild in die Mitte der Seite, höchstens 70 % groß; danach ausgewählt mit Werkzeug Auswahl. */
    fun addImage(heftPageId: String, img: ScannedPage) {
        val pageH = page(heftPageId).value?.height ?: HeftPage.HEIGHT.toDouble()
        val k = minOf(HeftPage.WIDTH * 0.7 / img.width, pageH * 0.7 / img.height, 1.0)
        val w = img.width * k
        val h = img.height * k
        write(after = { e ->
            e.ids.firstOrNull()?.let { id ->
                lasso = null
                objSel = ObjSel(heftPageId, ObjKind.IMAGE, id)
            }
        }) { it.heftAddImage(pageId, heftPageId, img.jpeg, "image/jpeg", (HeftPage.WIDTH - w) / 2, (pageH - h) / 2, w, h) }
    }

    fun undo() { lasso = null; objSel = null; stepUndo(isRedo = false) }

    fun redo() { lasso = null; objSel = null; stepUndo(isRedo = true) }

    /** Aktualisiert `canUndo`/`canRedo` aus dem Rust-Kern (z. B. nach direktem Import ins offene Heft). */
    fun syncUndo() {
        viewModelScope.launch { syncUndoNow() }
    }

    /** Aktualisiert `hasClipboard` aus der gemeinsamen Zwischenablage des Rust-Kerns. */
    fun syncClipboard() {
        viewModelScope.launch { syncClipboardNow() }
    }

    private data class StrokeBatch(val strokes: List<HeftChange.AddStroke>, val pages: Set<String>)

    private fun queueStroke(change: HeftChange.AddStroke) {
        strokeBatch += change
        batchJob?.cancel()
        batchJob = store.scope.launch(Dispatchers.Main.immediate) {
            delay(STROKE_BATCH_MS)
            val pending = takeStrokeBatch() ?: return@launch
            commitBatchAsync(pending, scheduleOcr = true)
        }
    }

    private fun takeStrokeBatch(): StrokeBatch? {
        batchJob?.cancel()
        batchJob = null
        if (strokeBatch.isEmpty()) return null
        val strokes = strokeBatch.toList()
        val pages = strokeBatch.mapTo(HashSet()) { it.page }
        strokeBatch.clear()
        return StrokeBatch(strokes, pages)
    }

    private fun groupStrokeRuns(strokes: List<HeftChange.AddStroke>): List<Pair<String, List<HeftStroke>>> {
        val runs = ArrayList<Pair<String, ArrayList<HeftStroke>>>()
        for (s in strokes) {
            val last = runs.lastOrNull()
            if (last != null && last.first == s.page) last.second += s.stroke
            else runs += s.page to arrayListOf(s.stroke)
        }
        return runs
    }

    /**
     * Schreiben im App-Bereich statt in `viewModelScope`: Wartet eine Änderung noch auf [writes], wenn der Tab
     * geschlossen wird, geht sie nicht verloren. Zustand und Puffer bleiben auf dem Hauptthread.
     */
    private fun persist(block: suspend CoroutineScope.() -> Unit) {
        store.scope.launch(Dispatchers.Main.immediate, block = block)
    }

    private fun commitBatchAsync(pending: StrokeBatch, scheduleOcr: Boolean) {
        persist {
            writes.withLock { commitBatchLocked(pending, scheduleOcr) }
        }
    }

    // funktion: heft.speichern
    private suspend fun commitBatchLocked(pending: StrokeBatch?, scheduleOcr: Boolean = true, updateUndo: Boolean = true) {
        if (pending == null) return
        val succeededPages = HashSet<String>()
        for ((heftPageId, strokes) in groupStrokeRuns(pending.strokes)) {
            runCatching {
                store.write {
                    Profiler.measure("heft", "save") {
                        it.heftCommitStrokes(pageId, heftPageId, strokes, emptyList())
                    }
                }
            }.onSuccess { edit ->
                if (edit.undo != "[]") {
                    succeededPages.add(heftPageId)
                    changed()
                }
            }.onFailure {
                overlayResetRev++
                _messages.tryEmit(it.message ?: "Änderung nicht möglich")
            }
            // Weiter mit den anderen Seiten: Ihre Striche gingen sonst verloren, nur weil z. B. ein Sync eine Seite gelöscht hat.
        }
        if (scheduleOcr) succeededPages.forEach(indexer::schedule)
        if (updateUndo) syncUndoNow()
    }

    private fun edit(change: () -> HeftChange) = write { it.heftApply(pageId, listOf(change())) }

    /** Eine Änderung schreiben; [after] läuft nach Erfolg mit dem Ergebnis, [failed] sonst. */
    private fun write(after: suspend (HeftEdit) -> Unit = {}, failed: () -> Unit = {}, block: (ImpalaCore) -> HeftEdit) {
        val pending = takeStrokeBatch()
        persist {
            writes.withLock {
                commitBatchLocked(pending, updateUndo = false)
                runCatching { store.write(block) }
                    .onSuccess { record(it); after(it) }
                    .onFailure { failed(); _messages.tryEmit(it.message ?: "Änderung nicht möglich") }
                syncUndoNow()
            }
        }
    }

    /** Nach einer erfolgreichen Änderung: lokalen Verlauf anstoßen (der Undo-Stapel liegt im Kern). */
    private fun record(edit: HeftEdit) {
        if (edit.undo != "[]") changed()
    }

    /** Rückgängig bzw. Wiederholen im zentralen Undo-Stapel des Rust-Kerns ausführen. */
    private fun stepUndo(isRedo: Boolean) {
        val pending = takeStrokeBatch()
        persist {
            writes.withLock {
                commitBatchLocked(pending, updateUndo = false)
                runCatching {
                    store.write { if (isRedo) it.heftRedo(pageId) else it.heftUndo(pageId) }
                }.onSuccess { result ->
                    applyUndoState(result)
                    if (result.changed) {
                        lasso = null
                        objSel = null
                        overlayResetRev++
                    }
                }.onFailure {
                    _messages.tryEmit(it.message ?: "Änderung nicht möglich")
                    syncUndoNow()
                }
            }
        }
    }

    private suspend fun syncUndoNow() {
        val state = runCatching { withContext(Dispatchers.IO) { store.core.heftUndoState(pageId) } }.getOrNull() ?: return
        applyUndoState(state)
    }

    private suspend fun syncClipboardNow() {
        val has = runCatching { withContext(Dispatchers.IO) { store.core.heftHasClipboard() } }.getOrNull() ?: return
        hasClipboard = has
    }

    private fun applyUndoState(state: HeftUndoState) {
        canUndo = state.canUndo
        canRedo = state.canRedo
    }

    private fun applyUndoState(result: HeftUndoResult) {
        canUndo = result.canUndo
        canRedo = result.canRedo
    }

    // Ganz unten: `launch` läuft auf dem Hauptthread sofort los und braucht nicht zu warten, wenn der Kern
    // schnell genug ist. Weiter oben waren `canUndo` und andere dann noch nicht angelegt (Absturz beim Öffnen).
    init {
        viewModelScope.launch {
            val loaded = HeftTools.fromJson(prefs.heftTools.first())
            if (!toolsModified) tools = loaded.copy(tool = tools.tool, expanded = tools.expanded)
        }
        // Beim Öffnen: ältere PDF-Seiten und Scans (seitenfüllendes Bild) werden Seitenhintergrund.
        viewModelScope.launch {
            runCatching { store.write { it.heftAdoptBackgrounds(pageId) } }
            syncUndoNow()
            syncClipboardNow()
        }
    }

    private companion object {
        const val STROKE_BATCH_MS = 350L
    }
}

