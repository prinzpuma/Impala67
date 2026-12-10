package org.impala67.app.study

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import org.impala67.app.ui.theme.Impala
import uniffi.impala_ffi.CoreException
import uniffi.impala_ffi.MdInlineKind
import uniffi.impala_ffi.mdInlineRuns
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

/** ISO-Zeitpunkt → „dd.MM.yyyy“ (leer bei fehlendem oder unlesbarem Wert). */
fun formatDate(iso: String): String = runCatching {
    DateTimeFormatter.ofPattern("dd.MM.yyyy").format(Instant.parse(iso).atZone(ZoneId.systemDefault()))
}.getOrDefault("")

/** ISO-Zeitpunkt → „HH:mm“. */
fun formatTime(iso: String): String = runCatching {
    DateTimeFormatter.ofPattern("HH:mm").format(Instant.parse(iso).atZone(ZoneId.systemDefault()))
}.getOrDefault("")

private val IMAGE = Regex("""!\[[^\]]*]\([^)]*\)""")
private val TAGS = Regex("""<[^>]+>""")

/** Läufe aus dem Kern (`mdInlineRuns`); Marker entfallen, Markierungen/Farben als Hintergrund. */
private fun AnnotatedString.Builder.inline(text: String, mark: Color, code: Color) {
    for (run in mdInlineRuns(text)) {
        if (run.kind == MdInlineKind.MARKER) continue
        val st = run.style
        var style = SpanStyle()
        if (st.bold) style = style.merge(SpanStyle(fontWeight = FontWeight.Bold))
        if (st.italic) style = style.merge(SpanStyle(fontStyle = FontStyle.Italic))
        if (st.bg != null) style = style.merge(SpanStyle(background = mark))
        if (st.code) style = style.merge(SpanStyle(background = code))
        withStyle(style) { append(text.substring(run.start.toInt(), run.end.toInt())) }
    }
}

/** Markdown einer Kartenseite als Text: **fett**, ==Markierung==, *kursiv*, `Code`; Bilder/HTML entfallen. */
fun cardAnnotated(markdown: String, mark: Color, code: Color): AnnotatedString {
    val clean = markdown.replace(IMAGE, "[Bild]").replace(TAGS, "")
    return buildAnnotatedString { inline(clean, mark, code) }
}

/**
 * Anzeige einer Kartenseite. Vorerst eine kleine Inline-Darstellung (reicht für Lückentext-Karten:
 * `**[…]**` vorn, `**==Antwort==**` hinten); sobald der Editor-Teil ein `MarkdownView` liefert,
 * wird nur der Rumpf dieser Funktion ersetzt.
 */
@Composable
fun CardContent(markdown: String, modifier: Modifier = Modifier, style: TextStyle = androidx.compose.material3.MaterialTheme.typography.titleLarge) {
    val c = Impala.colors
    val text = cardAnnotated(markdown, c.accent.copy(alpha = 0.22f), c.text.copy(alpha = 0.08f))
    SelectionContainer { Text(text, modifier, style = style, color = c.text) }
}
