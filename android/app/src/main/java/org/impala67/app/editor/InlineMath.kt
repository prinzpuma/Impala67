package org.impala67.app.editor

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt

/** Kennung der Inline-Formeln im [AnnotatedString] (`appendInlineContent`), danach folgt der TeX-Text. */
internal const val MATH_PREFIX = "math:"

// Tag, unter dem Compose `appendInlineContent` ablegt (foundation `InlineTextContent.kt`).
private const val INLINE_TAG = "androidx.compose.foundation.text.inlineContent"

/** Gemessene Größe (dp) je Schriftgröße und Formel, damit Platzhalter beim nächsten Zeichnen sofort passen. */
private val mathSizes = mutableStateMapOf<Pair<Int, String>, Pair<Float, Float>>()

private const val MIN_MATH_PX = 9

/** KaTeX steht mittig zur Zeile etwas zu hoch: Anteil der Schriftgröße bis zur Grundlinie des Texts. */
private const val BASELINE_SHIFT = 0.17f

/**
 * Text mit Inline-Formeln (`$…$`, `\(…\)`) wie in der PWA als KaTeX gesetzt (editor-inline.js
 * `.inline-math`). Ohne Formeln ist das ein normales [Text]. Die Formel folgt der Schriftgröße; ist
 * sie breiter als die Zeile, wird sie kleiner gesetzt statt abgeschnitten.
 */
@Composable
internal fun MathText(text: AnnotatedString, modifier: Modifier = Modifier, style: TextStyle = TextStyle.Default) {
    val ids = remember(text) { text.getStringAnnotations(INLINE_TAG, 0, text.length).map { it.item }.filter { it.startsWith(MATH_PREFIX) }.distinct() }
    if (ids.isEmpty()) {
        Text(text, modifier, style = style)
        return
    }
    val density = LocalDensity.current
    val fontScale = density.fontScale
    var lineWidth by remember { mutableFloatStateOf(Float.MAX_VALUE) }
    val fullPx = if (style.fontSize.isSp) (style.fontSize.value * MATH_PX / NOTE_TEXT_SP).roundToInt() else MATH_PX.toInt()
    val content = ids.associateWith { id ->
        val tex = id.removePrefix(MATH_PREFIX)
        // Vor dem ersten Messen grob: 0,55 em je Zeichen.
        val full = mathSizes[fullPx to tex]
        val px = if (full == null || full.first <= lineWidth) fullPx
        else (fullPx * lineWidth / full.first).toInt().coerceIn(minOf(MIN_MATH_PX, fullPx), fullPx)
        val size = px to tex
        val (w, h) = mathSizes[size] ?: ((tex.length * 0.55f * px).coerceIn(12f, lineWidth.coerceAtLeast(12f)) to px * 1.25f)
        InlineTextContent(Placeholder((w / fontScale).sp, (h / fontScale).sp, PlaceholderVerticalAlign.TextCenter)) {
            // Je Formel und Größe eine eigene WebView, sonst landete die Messung unter dem alten Schlüssel.
            key(size) {
                InlineMathView(tex, px, onSize = { nw, nh -> if (mathSizes[size] != (nw to nh)) mathSizes[size] = nw to nh }, Modifier.fillMaxSize().offset(y = (px * BASELINE_SHIFT).dp))
            }
        }
    }
    val measured = modifier.layout { measurable, constraints ->
        if (constraints.hasBoundedWidth) lineWidth = constraints.maxWidth / density.density
        val placeable = measurable.measure(constraints)
        layout(placeable.width, placeable.height) { placeable.place(0, 0) }
    }
    Text(text, measured, style = style, inlineContent = content)
}
