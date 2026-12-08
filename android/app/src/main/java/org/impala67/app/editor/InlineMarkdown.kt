package org.impala67.app.editor

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import uniffi.impala_ffi.MdInlineKind
import uniffi.impala_ffi.MdInlineRun
import uniffi.impala_ffi.mdInlineRuns
import org.impala67.app.ui.theme.ImpalaColors

/**
 * Inline-Markdown der PWA (web/editor-inline.js `inlineHtml`) als [AnnotatedString]. Die Läufe (fett,
 * kursiv, Farben, Code, Formeln, Links, `[[Wiki-Links]]` …) liefert der Kern (`mdInlineRuns`).
 * Block-Markdown kommt nie hierher, sondern aus dem Kern (`markdownToBlocks`).
 *
 * Zwei Arten: Anzeige ([keepMarkers] = false, Zeichen verschwinden, Links sind klickbar) und
 * Bearbeiten ([keepMarkers] = true, der Text bleibt zeichengleich, Markierungen sind nur abgeblendet,
 * damit die Cursor-Positionen stimmen).
 */
internal class InlineStyler(
    private val c: ImpalaColors,
    private val keepMarkers: Boolean,
    private val onLink: (String) -> Unit = {},
) {
    fun build(text: String): AnnotatedString = buildAnnotatedString {
        for (run in mdInlineRuns(text)) {
            val part = text.substring(run.start.toInt(), run.end.toInt())
            val link = run.link
            when {
                run.kind == MdInlineKind.MARKER -> if (keepMarkers) withStyle(SpanStyle(color = c.text2.copy(alpha = 0.55f))) { append(part) }
                // Anzeige: KaTeX-Formel als Platzhalter im Text (InlineMath.kt); beim Bearbeiten Quelltext.
                run.kind == MdInlineKind.MATH && !keepMarkers -> appendInlineContent(MATH_PREFIX + part, part)
                link != null && !keepMarkers ->
                    withLink(LinkAnnotation.Clickable(link, TextLinkStyles(style(run))) { onLink(link) }) { append(part) }
                else -> withStyle(style(run)) { append(part) }
            }
        }
    }

    private fun style(run: MdInlineRun): SpanStyle {
        val color = run.color
        val bg = run.bg
        return SpanStyle(
            fontWeight = if (run.bold) FontWeight.Bold else null,
            fontStyle = if (run.italic) FontStyle.Italic else null,
            fontFamily = if (run.code || run.kind == MdInlineKind.MATH) FontFamily.Monospace else null,
            color = when {
                run.link != null -> c.accent
                color != null -> rgb(color)
                run.code -> rgb("red")
                else -> Color.Unspecified
            },
            background = when {
                bg != null -> rgb(bg).copy(alpha = 0.28f)
                run.code -> c.surfaceHover
                else -> Color.Unspecified
            },
            textDecoration = TextDecoration.combine(
                listOfNotNull(
                    TextDecoration.LineThrough.takeIf { run.strike },
                    TextDecoration.Underline.takeIf { run.underline || run.link != null },
                ),
            ),
        )
    }

    private fun rgb(name: String): Color = inlineColor(name, c.isDark)
}

/** Bearbeiten: Text bleibt zeichengleich, nur die Darstellung ändert sich. */
internal class InlineTransformation(private val styler: InlineStyler) : VisualTransformation {
    override fun filter(text: AnnotatedString) = TransformedText(styler.build(text.text), OffsetMapping.Identity)
}

/** `--c-<name>` aus variables.css / `body.light`. */
internal fun inlineColor(name: String, dark: Boolean): Color {
    val v = if (dark) {
        when (name) {
            "red" -> 0xFFFF7369; "orange" -> 0xFFFFA344; "yellow" -> 0xFFFFDC49; "green" -> 0xFF4DAB9A
            "blue" -> 0xFF529CCA; "purple" -> 0xFF9A6DD7; "pink" -> 0xFFE255A1; else -> 0xFF9B9B9B
        }
    } else {
        when (name) {
            "red" -> 0xFFC4554D; "orange" -> 0xFFCB7B37; "yellow" -> 0xFFC29343; "green" -> 0xFF548164
            "blue" -> 0xFF487CA5; "purple" -> 0xFF8A67AB; "pink" -> 0xFFB35488; else -> 0xFF787774
        }
    }
    return Color(v)
}
