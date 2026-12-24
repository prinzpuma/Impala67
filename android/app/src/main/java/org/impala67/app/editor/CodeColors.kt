package org.impala67.app.editor

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import uniffi.impala_ffi.CodeTone
import uniffi.impala_ffi.codeSpans

/** Code mit den Farben des Kerns (`codeSpans`); unbekannte Sprache bleibt einfarbig. */
internal fun highlightCode(language: String, text: String, dark: Boolean): AnnotatedString = buildAnnotatedString {
    append(text)
    val styles = if (dark) DARK else LIGHT
    for (span in codeSpans(language, text)) addStyle(styles.getValue(span.tone), span.start.toInt(), span.end.toInt())
}

/** Farbiger Code im Eingabefeld; der Text selbst bleibt unverändert. */
internal class CodeTransformation(private val language: String, private val dark: Boolean) : VisualTransformation {
    override fun filter(text: AnnotatedString): TransformedText =
        // Sehr langer Code bleibt beim Tippen einfarbig: Er würde bei jedem Zeichen neu zerlegt.
        if (text.length > MAX_LIVE_CHARS) TransformedText(text, OffsetMapping.Identity)
        else TransformedText(highlightCode(language, text.text, dark), OffsetMapping.Identity)

    private companion object {
        const val MAX_LIVE_CHARS = 20_000
    }
}

/** GitHub-Farben wie `github-dark` und `github` von highlight.js (PWA). */
private val DARK = codeStyles(
    keyword = 0xFFFF7B72, title = 0xFFD2A8FF, constant = 0xFF79C0FF, literal = 0xFFA5D6FF, builtin = 0xFFFFA657,
    comment = 0xFF8B949E, tag = 0xFF7EE787, section = 0xFF1F6FEB, bullet = 0xFFF2CC60,
    addition = 0xFFAFF5B4 to 0xFF033A16, deletion = 0xFFFFDCD7 to 0xFF67060C,
)

private val LIGHT = codeStyles(
    keyword = 0xFFD73A49, title = 0xFF6F42C1, constant = 0xFF005CC5, literal = 0xFF032F62, builtin = 0xFFE36209,
    comment = 0xFF6A737D, tag = 0xFF22863A, section = 0xFF005CC5, bullet = 0xFF735C0F,
    addition = 0xFF22863A to 0xFFF0FFF4, deletion = 0xFFB31D28 to 0xFFFFEEF0,
)

private fun codeStyles(
    keyword: Long, title: Long, constant: Long, literal: Long, builtin: Long, comment: Long, tag: Long, section: Long, bullet: Long,
    addition: Pair<Long, Long>, deletion: Pair<Long, Long>,
): Map<CodeTone, SpanStyle> = CodeTone.entries.associateWith { tone ->
    when (tone) {
        CodeTone.KEYWORD -> SpanStyle(Color(keyword))
        CodeTone.TITLE -> SpanStyle(Color(title))
        CodeTone.CONSTANT -> SpanStyle(Color(constant))
        CodeTone.LITERAL -> SpanStyle(Color(literal))
        CodeTone.BUILTIN -> SpanStyle(Color(builtin))
        CodeTone.COMMENT -> SpanStyle(Color(comment))
        CodeTone.TAG -> SpanStyle(Color(tag))
        CodeTone.SECTION -> SpanStyle(Color(section), fontWeight = FontWeight.Bold)
        CodeTone.BULLET -> SpanStyle(Color(bullet))
        CodeTone.EMPHASIS -> SpanStyle(fontStyle = FontStyle.Italic)
        CodeTone.STRONG -> SpanStyle(fontWeight = FontWeight.Bold)
        CodeTone.ADDITION -> SpanStyle(Color(addition.first), background = Color(addition.second))
        CodeTone.DELETION -> SpanStyle(Color(deletion.first), background = Color(deletion.second))
    }
}
