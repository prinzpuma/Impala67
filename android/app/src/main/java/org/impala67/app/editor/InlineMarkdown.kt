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
import org.impala67.app.ui.theme.ImpalaColors
import uniffi.impala_ffi.MdInlineKind
import uniffi.impala_ffi.MdInlineStyle
import uniffi.impala_ffi.mdInlineRuns

/**
 * Inline-Markdown der PWA (web/editor-inline.js `inlineHtml`) als [AnnotatedString]: fett, kursiv,
 * durchgestrichen, unterstrichen, Markierung, Farben, Code, Formeln, Links und `[[Wiki-Links]]`.
 * Block-Markdown kommt nie hierher, sondern aus dem Kern (`markdownToBlocks`).
 *
 * Zwei Arten: Anzeige ([keepMarkers] = false, Zeichen verschwinden, Links sind klickbar) und
 * Bearbeiten ([keepMarkers] = true, der Text bleibt zeichengleich, Markierungen sind nur abgeblendet,
 * damit die Cursor-Positionen stimmen).
 */
internal class InlineStyler(
    private val c: ImpalaColors,
    private val keepMarkers: Boolean,
    private val linkColor: Color = c.text,
    private val onLink: (String) -> Unit = {},
) {
    /** Läufe kommen aus dem Kern (`mdInlineRuns`), hier entsteht nur die Darstellung. */
    fun build(text: String): AnnotatedString = buildAnnotatedString {
        for (run in mdInlineRuns(text)) {
            val part = text.substring(run.start.toInt(), run.end.toInt())
            when (run.kind) {
                MdInlineKind.MARKER -> if (keepMarkers) withStyle(SpanStyle(color = c.text2.copy(alpha = 0.55f))) { append(part) }
                // Anzeige: KaTeX-Formel als Platzhalter im Text (InlineMath.kt); beim Bearbeiten Quelltext.
                MdInlineKind.MATH -> if (keepMarkers) withStyle(CODE) { append(part) } else appendInlineContent(MATH_PREFIX + part, part)
                MdInlineKind.TEXT -> text(part, run.style)
            }
        }
    }

    private fun AnnotatedString.Builder.text(part: String, st: MdInlineStyle) {
        var style = SpanStyle()
        if (st.bold) style = style.merge(SpanStyle(fontWeight = FontWeight.Bold))
        if (st.italic) style = style.merge(SpanStyle(fontStyle = FontStyle.Italic))
        val deco = listOfNotNull(
            TextDecoration.LineThrough.takeIf { st.strike },
            TextDecoration.Underline.takeIf { st.underline },
        )
        if (deco.isNotEmpty()) style = style.merge(SpanStyle(textDecoration = TextDecoration.combine(deco)))
        if (st.code) style = style.merge(CODE.copy(color = rgb("red"), background = c.surfaceHover))
        st.color?.let { style = style.merge(SpanStyle(color = rgb(it))) }
        st.bg?.let { style = style.merge(SpanStyle(background = rgb(it).copy(alpha = if (it == "yellow") 0.35f else 0.28f))) }
        val target = st.link
        if (target == null) {
            withStyle(style) { append(part) }
            return
        }
        val linkStyle = style.merge(SpanStyle(color = linkColor, textDecoration = TextDecoration.Underline))
        if (keepMarkers) {
            withStyle(linkStyle) { append(part) }
        } else {
            withLink(LinkAnnotation.Clickable(target, TextLinkStyles(linkStyle)) { onLink(target) }) { append(part) }
        }
    }

    private fun rgb(name: String): Color = inlineColor(name, c.isDark)

    private companion object {
        val CODE = SpanStyle(fontFamily = FontFamily.Monospace)
    }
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
