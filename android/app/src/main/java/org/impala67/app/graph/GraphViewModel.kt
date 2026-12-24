package org.impala67.app.graph

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import org.impala67.app.ai.withAssistant
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.settings.DevicePrefs
import uniffi.impala_ffi.GraphKind
import uniffi.impala_ffi.GraphListener
import uniffi.impala_ffi.GraphMap
import uniffi.impala_ffi.GraphNode
import uniffi.impala_ffi.GraphQuestion
import uniffi.impala_ffi.GraphTopicChoice

internal enum class GraphView(val label: String) { TOPICS("Themen"), PAGES("Seiten") }

/** Meldung unter der Kopfzeile (`.graph-status`); [action] beschriftet den Knopf, der neu analysiert. */
internal data class GraphStatus(val title: String, val text: String = "", val busy: Boolean = false, val action: String? = null)

/** Gelesene Karte; [map] ist `null`, wenn es noch keine gibt. */
internal data class LoadedMap(val map: GraphMap?, val topics: List<GraphTopicChoice> = emptyList(), val stale: Boolean = false)

/** Auswahl als ID, damit sie eine neue Karte übersteht: genau eins von beiden. */
internal data class Picked(val node: String? = null, val region: String? = null)

/** Verbindungsfrage zu zwei verwandten Unterthemen. */
internal data class Synth(val question: GraphQuestion? = null, val error: String? = null, val saved: Boolean = false) {
    val busy get() = question == null && error == null
}

/** Zustand des Wissensgraphen (web/graph.js); Anordnung, Lernstand, Analyse und Bearbeiten liegen im Kern. */
internal class GraphViewModel(private val store: ImpalaStore, private val prefs: DevicePrefs) : ViewModel() {
    val topics: StateFlow<LoadedMap?> = store.query(viewModelScope, Touches.any(Touches.settings, Touches.cards)) { core ->
        LoadedMap(core.topicMap(System.currentTimeMillis()), core.graphTopics(), core.graphIsStale())
    }
    val pages: StateFlow<LoadedMap?> = store.query(viewModelScope, Touches.pagesMeta) { LoadedMap(it.pageMap()) }

    var view by mutableStateOf(GraphView.TOPICS)
        private set
    var picked by mutableStateOf<Picked?>(null)
        private set
    var filter by mutableStateOf<GraphKind?>(null)
    var query by mutableStateOf("")
    var searching by mutableStateOf(false)
    var editing by mutableStateOf(false)
    var synth by mutableStateOf<Synth?>(null)
        private set
    var status by mutableStateOf<GraphStatus?>(null)
        private set
    /** Wartende Verbindung (Ausgangsort, Voraussetzung?): Der nächste Tipp wählt das Ziel. */
    var linking by mutableStateOf<Pair<String, Boolean>?>(null)
        private set
    private var analysing = false
    private var staleHidden = false

    fun show(next: GraphView) {
        if (next == view) return
        view = next
        picked = null
        filter = null
        dismissStatus()
        closeSearch()
    }

    fun pick(next: Picked?) {
        val from = linking
        if (from != null && next != null) {
            next.node?.let { finishLink(from, it) }
            return
        }
        if (next?.node != picked?.node) { editing = false; synth = null }
        picked = next
    }

    fun closeSearch() { query = ""; searching = false }

    /** Schließt die Meldung und bricht dabei ein begonnenes Verbinden ab. */
    fun dismissStatus() {
        if (status == null) staleHidden = true
        status = null
        linking = null
    }

    /** Laufende Meldung, sonst der Hinweis auf neue Lerninhalte. */
    fun shownStatus(loaded: LoadedMap?): GraphStatus? = status
        ?: GraphStatus("Neue Lerninhalte", "Die Landkarte kennt sie noch nicht.", action = "Neu analysieren").takeIf { loaded?.stale == true && !staleHidden }

    fun matches(n: GraphNode): Boolean {
        val q = query.trim()
        return (filter == null || n.kind == filter) && (q.isEmpty() || n.title.contains(q, true) || n.description.contains(q, true))
    }

    fun analyse() {
        if (analysing) return
        analysing = true
        status = GraphStatus("Analyse startet", busy = true)
        val listener = object : GraphListener {
            override fun onStatus(title: String, text: String) {
                viewModelScope.launch { if (analysing) status = GraphStatus(title, text, busy = true) }
            }
        }
        viewModelScope.launch {
            val result = runCatching { withAssistant(store, prefs) { it.analyseGraph(listener) } }
            analysing = false
            status = result.fold({
                picked = null
                val gaps = if (it.gaps > 0u) ", " + count(it.gaps, "mögliche Lücke", "mögliche Lücken") else ""
                GraphStatus("Landkarte aktualisiert", "${count(it.skills, "Unterthema", "Unterthemen")} aus ${it.cards} Karten$gaps.")
            }, { GraphStatus("Analyse fehlgeschlagen", it.message.orEmpty(), action = "Erneut versuchen") })
        }
    }

    fun saveSkill(id: String, title: String, topicId: String) {
        viewModelScope.launch {
            runCatching { store.write { it.graphSaveSkill(id, title, topicId) } }
                .onSuccess { editing = false }
                .onFailure { status = GraphStatus("Speichern fehlgeschlagen", it.message.orEmpty()) }
        }
    }

    fun startLink(prereq: Boolean) {
        linking = (picked?.node ?: return) to prereq
        picked = null
        editing = false
        status = GraphStatus("Ziel antippen", if (prereq) "Wofür ist das die Voraussetzung?" else "Womit ist das verwandt?")
    }

    private fun finishLink(link: Pair<String, Boolean>, target: String) {
        val (from, prereq) = link
        if (from == target) return
        linking = null
        viewModelScope.launch {
            val linked = runCatching { store.write { it.graphLink(from, target, prereq) } }
            picked = Picked(node = if (linked.getOrDefault(false)) target else from)
            status = linked.fold(
                { if (it) null else GraphStatus("Verbindung nicht möglich", "Die beiden setzen sich sonst gegenseitig voraus.") },
                { GraphStatus("Speichern fehlgeschlagen", it.message.orEmpty()) },
            )
        }
    }

    /** Frage, die [a] und [b] verbindet, von der KI. */
    fun ask(a: GraphNode, b: GraphNode) {
        synth = Synth()
        viewModelScope.launch {
            val answer = runCatching { withAssistant(store, prefs) { it.graphQuestion(a.title, b.title) } }
                .fold({ Synth(it) }, { Synth(error = "Fehlgeschlagen: ${it.message.orEmpty()}") })
            if (picked?.node == a.id) synth = answer
        }
    }

    fun keepQuestion() {
        val kept = synth ?: return
        val q = kept.question ?: return
        viewModelScope.launch {
            runCatching { store.write { it.createCard("🧩 " + q.frage, q.antwort, "Synthese", null) } }
                .onSuccess { if (synth === kept) synth = kept.copy(saved = true) }
                .onFailure { status = GraphStatus("Speichern fehlgeschlagen", it.message.orEmpty()) }
        }
    }
}

internal fun count(n: UInt, one: String, many: String) = "$n " + if (n == 1u) one else many
internal fun count(n: Int, one: String, many: String) = count(n.toUInt(), one, many)
