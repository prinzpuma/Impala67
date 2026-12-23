package org.impala67.app.study

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextStyle
import androidx.compose.foundation.text.selection.SelectionContainer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import org.impala67.app.core.ImpalaStore
import org.impala67.app.editor.CardMarkdown
import uniffi.impala_ffi.CoreException
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.TimeZone

/** Versatz der Ortszeit zu UTC für die Tagesgrenze des Kerns (MEZ +60, MESZ +120). */
fun utcOffsetMinutes(): Int = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60_000

/** Ortszeit für Tagesgrenzen im Kern: Versatz je Zeitpunkt (Sommer-/Winterzeit des jeweiligen Datums). */
class SystemZone(private val zone: ZoneId = ZoneId.systemDefault()) : uniffi.impala_ffi.DeviceZone {
    override fun offsetMinutes(utcMs: Long): Int = zone.rules.getOffset(Instant.ofEpochMilli(utcMs)).totalSeconds / 60
}

/** Name des Standard-Stapels (nicht umbenennbar, nicht löschbar). */
const val DEFAULT_DECK = "Standard"

/** Trennzeichen zwischen Eltern- und Unterstapel. */
const val DECK_SEP = "::"

/** Letzter Namensteil: „Mathe::Analysis“ → „Analysis“. */
fun deckLabel(name: String): String = uniffi.impala_ffi.deckLabel(name)

/** Elternteil eines Stapels („“ für oberste Ebene). */
fun deckParent(name: String): String = uniffi.impala_ffi.deckParent(name) ?: ""

/** Fehlertext des Kerns ohne Typ-Präfix. */
fun Throwable.reason(): String = when (this) {
    is CoreException.Invalid -> reason
    is CoreException.Storage -> reason
    is CoreException.NotFound -> reason
    is CoreException.Rule -> reason
    else -> message ?: "Unbekannter Fehler"
}

/** Schreibaufruf im Hintergrund; ein Fehler des Kerns landet als Text in [error]. */
fun CoroutineScope.guarded(error: MutableStateFlow<String?>, block: suspend () -> Unit) {
    launch {
        try {
            block()
        } catch (e: CoreException) {
            error.value = e.reason()
        }
    }
}

/** ISO-Zeitpunkt → „HH:mm“. */
fun formatTime(iso: String): String = runCatching {
    DateTimeFormatter.ofPattern("HH:mm").format(Instant.parse(iso).atZone(ZoneId.systemDefault()))
}.getOrDefault("")

/** Eine Kartenseite in der Schrift [style]: Text mit Formeln, Bildern, Listen, Code … wie in der PWA. */
// funktion: lernen.karten-inhalt
@Composable
fun CardContent(markdown: String, store: ImpalaStore, style: TextStyle, modifier: Modifier = Modifier) {
    SelectionContainer(modifier) { CardMarkdown(markdown, style, store) }
}
