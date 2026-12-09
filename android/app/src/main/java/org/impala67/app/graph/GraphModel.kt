package org.impala67.app.graph

import org.impala67.app.study.stats.SCard
import org.json.JSONArray
import org.json.JSONObject

/** Version des gespeicherten Graphen wie `VERSION` in graph.js. */
const val GRAPH_VERSION = 5

data class Subject(val id: String, val name: String)
data class Topic(val id: String, val subjectId: String, val name: String)
data class Skill(
    val id: String,
    val subjectId: String,
    val topicId: String,
    val title: String,
    val description: String,
    val cardIds: List<String>,
    val prereqIds: List<String>,
    val gap: Boolean,
)
data class Bridge(val a: String, val b: String, val gap: Boolean)

/** Lernstand eines Unterthemas aus dem Kern (`skillMastery`, wie graph.js `mastery`). */
typealias Mastery = uniffi.impala_ffi.SkillMastery

/**
 * Wissensgraph aus `settings.knowledgeGraph` (synchronisiert wie in der PWA). [raw] bleibt das gespeicherte
 * JSON, damit Bearbeiten nur die geänderten Felder anfasst. Die Ansicht blendet archivierte Karten und
 * dadurch leere Unterthemen aus (`visibleGraph`).
 */
class KnowledgeGraph(val raw: JSONObject, cards: Map<String, SCard>, mastery: (Skill) -> Mastery) {
    val subjects: List<Subject>
    val topics: List<Topic>
    val skills: List<Skill>
    val bridges: List<Bridge>
    /** Lernstand je Unterthema (ID → [Mastery]). */
    val masteries: Map<String, Mastery>

    init {
        val all = raw.optJSONArray("skills").objects().map { s ->
            Skill(
                s.optString("id"), s.optString("subjectId"), s.optString("topicId"), s.optString("title"), s.optString("description"),
                s.optJSONArray("cardIds").strings().filter { it in cards }, s.optJSONArray("prereqIds").strings(), s.optBoolean("gap"),
            )
        }.filter { it.gap || it.cardIds.isNotEmpty() }
        val ids = all.map { it.id }.toSet()
        skills = all.map { it.copy(prereqIds = it.prereqIds.filter { p -> p in ids }) }
        val topicIds = skills.map { it.topicId }.toSet()
        val subjectIds = skills.map { it.subjectId }.toSet()
        topics = raw.optJSONArray("topics").objects().map { Topic(it.optString("id"), it.optString("subjectId"), it.optString("name")) }.filter { it.id in topicIds }
        subjects = raw.optJSONArray("subjects").objects().map { Subject(it.optString("id"), it.optString("name")) }.filter { it.id in subjectIds }
        bridges = raw.optJSONArray("bridges").objects().map { Bridge(it.optString("a"), it.optString("b"), it.optBoolean("gap")) }.filter { it.a in ids && it.b in ids }
        masteries = skills.associate { it.id to mastery(it) }
    }

    fun skill(id: String?) = skills.firstOrNull { it.id == id }

    /** Ebene im Voraussetzungsbaum (0 = ohne Voraussetzung). */
    fun level(s: Skill, seen: Set<String> = emptySet()): Int {
        if (s.id in seen) return 0
        val parents = s.prereqIds.mapNotNull(::skill)
        return if (parents.isEmpty()) 0 else 1 + parents.maxOf { level(it, seen + s.id) }
    }

    companion object {
        /** `null`, wenn kein (aktueller) Graph gespeichert ist. */
        fun of(settings: JSONObject, cards: Map<String, SCard>, mastery: (Skill) -> Mastery): KnowledgeGraph? {
            val g = settings.optJSONObject("knowledgeGraph") ?: return null
            if (g.optInt("v") != GRAPH_VERSION) return null
            return KnowledgeGraph(g, cards, mastery)
        }
    }
}

internal fun JSONArray?.objects(): List<JSONObject> = (0 until (this?.length() ?: 0)).mapNotNull { this!!.optJSONObject(it) }
internal fun JSONArray?.strings(): List<String> = (0 until (this?.length() ?: 0)).mapNotNull { this!!.optString(it).takeIf { s -> s.isNotEmpty() } }
