package org.impala67.app.home

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import org.impala67.app.ai.aiComplete
import org.impala67.app.core.ImpalaStore
import org.impala67.app.settings.DevicePrefs
import uniffi.impala_ffi.ArticleSource
import uniffi.impala_ffi.HomeArticleInput
import uniffi.impala_ffi.articleRequest
import uniffi.impala_ffi.articleText
import uniffi.impala_ffi.pickArticleTopic
import java.time.LocalDate

/** Zustand beim Schreiben des Tagesartikels: [busy] während die KI schreibt, sonst ggf. [error]. */
data class ArticleWriting(val busy: Boolean = false, val error: String = "")

/**
 * Tagesartikel schreiben (home-article.js `ensure`/`write`): höchstens ein Versuch je App-Start, leicht
 * verzögert. Thema, Notizen, Anfrage und Auswertung kommen aus dem Kern (`pickArticleTopic`, `planArticle`,
 * `articleRequest`, `articleText`); liegt der Artikel eines anderen Geräts schon vor, schreibt Android keinen.
 */
object HomeArticleWriter {
    private val _state = MutableStateFlow(ArticleWriting())
    val state: StateFlow<ArticleWriting> = _state.asStateFlow()
    private var tried = false

    private class ArticleError(message: String) : Exception(message)

    /** Startet höchstens einen Versuch je App-Start ([retry] erlaubt einen weiteren). */
    fun ensure(scope: CoroutineScope, store: ImpalaStore, prefs: DevicePrefs) {
        if (tried || _state.value.busy) return
        tried = true
        scope.launch {
            delay(1500)
            if (!store.write { due(it) }) return@launch
            _state.value = ArticleWriting(busy = true)
            val error = runCatching {
                val input = write(store, prefs)
                store.write { if (due(it)) it.saveHomeArticle(input) }
            }.exceptionOrNull()
            _state.value = ArticleWriting(error = error?.let { it.message?.ifBlank { null } ?: "KI nicht erreichbar." }.orEmpty())
        }
    }

    fun retry(scope: CoroutineScope, store: ImpalaStore, prefs: DevicePrefs) {
        if (_state.value.busy) return
        tried = false
        ensure(scope, store, prefs)
    }

    /** Fällig: eingeschaltet und noch keiner, oder der neueste ist gelesen und nicht von heute. */
    private fun due(core: uniffi.impala_ffi.ImpalaCore): Boolean {
        if (!core.settingsView().homeArticle) return false
        val a = core.homeArticles(1u).firstOrNull() ?: return true
        return a.readAt != null && a.day != LocalDate.now().toString()
    }

    private suspend fun write(store: ImpalaStore, prefs: DevicePrefs): HomeArticleInput {
        val (history, plan) = store.write { core ->
            val history = core.homeArticles(30u)
            val topic = pickArticleTopic(core.settingsView().homeTopics, history.map { it.topics.firstOrNull().orEmpty() })
            history to (topic to core.planArticle(topic))
        }
        val (topic, p) = plan
        if (p.notes.isEmpty() && topic == null) throw ArticleError("Noch keine Notizen mit Inhalt — trag Themen in den Einstellungen ein.")
        val request = articleRequest(p.subject, p.notes, history.map { it.title })
        val raw = aiComplete(store, prefs, request.prompt, request.system)
        val text = articleText(raw, p.notes.firstOrNull()?.title ?: p.topics.joinToString(" · "))
            ?: throw ArticleError("Die KI hat keinen Text geliefert.")
        return HomeArticleInput(
            null, LocalDate.now().toString(), text.title, text.body, p.topics, p.focus,
            p.notes.map { ArticleSource(it.id, it.title, it.archived) },
        )
    }
}
