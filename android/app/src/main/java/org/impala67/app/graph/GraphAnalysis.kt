package org.impala67.app.graph

import org.impala67.app.ai.aiComplete
import org.impala67.app.core.ImpalaStore
import org.impala67.app.settings.DevicePrefs
import org.impala67.app.study.stats.SCard
import org.json.JSONObject
import uniffi.impala_ffi.GraphCardInput
import uniffi.impala_ffi.GraphTaxonomy
import uniffi.impala_ffi.graphApplyGroup
import uniffi.impala_ffi.graphFallbackTaxonomy
import uniffi.impala_ffi.graphFinalize
import uniffi.impala_ffi.graphGroupPrompt
import uniffi.impala_ffi.graphParseTaxonomy
import uniffi.impala_ffi.graphTaxonomyPrompt
import java.time.Instant

/** Kennung der nativen Analyse im gespeicherten Graphen (`model`). */
const val ANDROID_MODEL = "android-ai"

internal fun SCard.toGraphInput() = GraphCardInput(id = id, deck = deck, front = front, back = "", pageId = pageId)

/**
 * Themenlandkarte neu ordnen (graph.js `analyse`), ohne Embeddings: Prompts, Taxonomie,
 * Auswertung, Zyklus-Entfernung und Brückenbau kommen aus dem Kern (`impala_model::graph`);
 * die App steuert nur die KI-Aufrufe und Statusmeldungen.
 */
class GraphAnalysis(private val store: ImpalaStore, private val prefs: DevicePrefs, private val onStatus: (String, String) -> Unit) {
    suspend fun run(cards: List<SCard>, old: JSONObject?, fingerprint: String): JSONObject {
        val inputs = cards.map { it.toGraphInput() }
        val taxByDeck = taxonomy(inputs)
        val groups = cards.groupBy { card ->
            val t = taxByDeck[card.deck] ?: graphFallbackTaxonomy(card.deck)
            t.subject to t.topic
        }
        val oldJson = old?.toString()
        val drafts = ArrayList<String>()
        var usedIds = emptyList<String>()
        for ((key, list) in groups) {
            val (subject, topic) = key
            for (chunk in list.chunked(80)) {
                val chunkInputs = chunk.map { it.toGraphInput() }
                onStatus("Strukturiere „$subject › $topic“", "Die KI ordnet ${chunk.size} Karten zu Unterthemen.")
                val spec = graphGroupPrompt(subject, topic, chunkInputs)
                val raw = aiComplete(store, prefs, spec.prompt, spec.system)
                val res = graphApplyGroup(subject, topic, chunkInputs, raw, oldJson, usedIds)
                drafts += res.draftsJson
                usedIds = res.usedIds
            }
        }
        val subjects = groups.keys.map { it.first }.distinct()
        val finalized = graphFinalize(subjects, drafts, oldJson, Instant.now().toString(), ANDROID_MODEL, fingerprint)
        return JSONObject(finalized)
    }

    private suspend fun taxonomy(inputs: List<GraphCardInput>): Map<String, GraphTaxonomy> {
        val spec = graphTaxonomyPrompt(inputs)
        onStatus("Erkenne Fächer und Themen", "Stapel sind nur Hinweise – die KI baut eine allgemeine Taxonomie.")
        val list = runCatching {
            val raw = aiComplete(store, prefs, spec.prompt, spec.system)
            graphParseTaxonomy(raw, spec.decks)
        }.getOrElse { spec.decks.map(::graphFallbackTaxonomy) }
        return list.associateBy { it.deck }
    }
}
