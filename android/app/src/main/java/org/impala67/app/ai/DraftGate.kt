package org.impala67.app.ai

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

/**
 * Gibt den wachsenden Entwurf höchstens alle 80 ms an [out] weiter (ai.js, `ChatModel.onDraft`): Jeder Stand zeichnet
 * das Markdown der ganzen Antwort neu, bei jedem Token ruckelten lange Antworten. Der letzte Stand kommt immer an.
 * Die Aufrufe kommen aus dem Lauf-Thread des Kerns und vom Hauptthread.
 */
class DraftGate(private val scope: CoroutineScope, private val out: MutableStateFlow<String>) {
    private var pending: String? = null
    private var flush: Job? = null
    private var publishedAt = 0L

    @Synchronized
    fun offer(text: String) {
        val wait = INTERVAL_MS - (System.nanoTime() / 1_000_000 - publishedAt)
        if (wait <= 0) return publish(text)
        pending = text
        if (flush == null) flush = scope.launch { delay(wait); flushPending() }
    }

    /** Entwurf verwerfen: Kein nachgereichter Stand darf ihn wieder füllen. */
    @Synchronized
    fun clear() {
        pending = null
        flush?.cancel()
        flush = null
        out.value = ""
    }

    @Synchronized
    private fun flushPending() {
        flush = null
        pending?.let(::publish)
    }

    private fun publish(text: String) {
        pending = null
        flush?.cancel()
        flush = null
        publishedAt = System.nanoTime() / 1_000_000
        out.value = text
    }

    private companion object {
        const val INTERVAL_MS = 80L
    }
}
