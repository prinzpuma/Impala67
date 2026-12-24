package org.impala67.app.heft.ink

import android.util.Log
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.impala67.app.core.ImpalaStore
import org.impala67.app.heft.HeftActivity

/**
 * Macht Heftseiten durchsuchbar (Gegenstück zu `heft-indexer.js`, Quelle `"android"`):
 * - Nach Strich-Änderungen wird die Seite verzögert erkannt (Handschrift und ungelesener Seitenhintergrund)
 *   und über `heftRecordOcr` gespeichert.
 *   Der Kern hängt den Text vorhandener Scan-Bilder an und beachtet die Rangfolge (`apple > android > pwa`).
 * - [startBackgroundScan] wertet im Leerlauf Seiten auf, die noch keinen Text haben oder bisher nur
 *   von der PWA erkannt wurden (`heftOcrJobs("android")`).
 */
class HeftIndexer(
    private val store: ImpalaStore,
    private val scope: CoroutineScope,
    private val heftId: String,
) : AutoCloseable {
    private val recognizer = HandwritingRecognizer()
    private val textRecognizer = BackgroundTextRecognizer()
    private val jobs = HashMap<String, Job>()

    /** Seite nach einer Änderung erneut erkennen; eine laufende Erkennung derselben Seite wird verworfen. */
    fun schedule(heftPageId: String) {
        jobs.remove(heftPageId)?.cancel()
        jobs[heftPageId] = scope.launch {
            delay(DEBOUNCE_MS)
            waitWhileWriting()
            try {
                indexOne(store, recognizer, textRecognizer, heftId, heftPageId)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.w(TAG, "Heftseite konnte nicht erkannt werden", e)
            }
        }
    }

    override fun close() {
        recognizer.close()
        textRecognizer.close()
    }

    companion object {
        private const val TAG = "HeftIndexer"
        private const val SRC = "android"
        // Akkuschonend: 15 s nach dem letzten Strich, 6 s Pause zwischen Hintergrund-Seiten, ruht beim Schreiben.
        private const val DEBOUNCE_MS = 15_000L
        private const val BG_START_DELAY_MS = 8_000L
        private const val BG_PAUSE_MS = 6_000L
        private const val MAX_FAILURES = 3
        private const val WRITING_QUIET_MS = 5_000L

        @Volatile
        private var bgJob: Job? = null

        private suspend fun waitWhileWriting() {
            while (HeftActivity.isWriting(WRITING_QUIET_MS)) {
                delay(2_000L)
            }
        }

        /** Handschrift und – falls noch ungelesen – den Seitenhintergrund in einem Durchgang erkennen. */
        private suspend fun indexOne(
            store: ImpalaStore,
            recognizer: HandwritingRecognizer,
            textRecognizer: BackgroundTextRecognizer,
            heftId: String,
            heftPageId: String,
        ) {
            val page = store.write { it.heftPage(heftId, heftPageId) }
            val strokeText = if (page.strokes.isEmpty()) "" else recognizer.recognize(page.strokes) ?: ""
            val bg = page.images.firstOrNull { it.background && it.ocr == null }
            val bgText = bg?.let { b ->
                store.write { it.heftImageData(heftId, heftPageId, b.id) }?.let { textRecognizer.recognize(it.bytes) }
            }
            store.write { it.heftRecordOcr(heftId, heftPageId, strokeText, bgText, SRC, page.contentKey) }
        }

        /**
         * Wertet im Leerlauf ungescannte oder nur von der PWA erkannte Heftseiten mit ML Kit auf.
         * Läuft höchstens einmal gleichzeitig und merkt sich in dieser Sitzung versuchte Seiten.
         */
        fun startBackgroundScan(store: ImpalaStore, scope: CoroutineScope) {
            if (bgJob?.isActive == true) return
            bgJob = scope.launch {
                delay(BG_START_DELAY_MS)
                val tried = HashSet<String>()
                BackgroundTextRecognizer().use { text -> HandwritingRecognizer().use { rec ->
                    // Eine kaputte Seite überspringen; erst mehrere Fehler in Folge heißen: Erkennung geht gerade nicht.
                    var failures = 0
                    while (failures < MAX_FAILURES) {
                        val jobs = store.write { it.heftOcrJobs(SRC) }
                            .filter { tried.add("${it.pageId}:${it.heftPageId}:${it.contentKey}") }
                        if (jobs.isEmpty()) break
                        for (next in jobs) {
                            waitWhileWriting()
                            try {
                                indexOne(store, rec, text, next.pageId, next.heftPageId)
                                failures = 0
                            } catch (e: CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                Log.w(TAG, "Hintergrund-Erkennung übersprungen", e)
                                if (++failures >= MAX_FAILURES) break
                            }
                            delay(BG_PAUSE_MS)
                        }
                    }
                } }
            }
        }

        fun stopBackgroundScan() {
            bgJob?.cancel()
            bgJob = null
        }
    }
}
