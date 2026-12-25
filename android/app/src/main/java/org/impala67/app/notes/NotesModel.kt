package org.impala67.app.notes

import androidx.compose.ui.graphics.Color
import org.impala67.app.ui.theme.ImpalaColors
import uniffi.impala_ffi.PageKind
import uniffi.impala_ffi.PageSummary
import uniffi.impala_ffi.ResolvedPageIcon
import uniffi.impala_ffi.displayPageTitle
import uniffi.impala_ffi.resolvePageIcon
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

/** Bereinigter Anzeigetitel über den Rust-Kern; leer heißt „Ohne Titel“. */
fun pageTitle(page: PageSummary): String = displayPageTitle(page.title).ifBlank { "Ohne Titel" }

/** Seiten zeigen einheitlich SVG-Symbole statt Emojis (aufgelöst im Rust-Kern). */
fun ownEmoji(@Suppress("UNUSED_PARAMETER") page: PageSummary): String? = null

/** Löst Symbolname und Farbe über den Rust-Kern auf (identisch zu PWA und iPad). */
fun resolvedPageIcon(page: PageSummary, isDb: Boolean = false, hasKids: Boolean = false): ResolvedPageIcon =
    resolvePageIcon(
        rawIcon = page.icon,
        title = page.title,
        kind = if (page.kind == PageKind.HEFT) "heft" else "note",
        isDb = isDb,
        hasPdf = false,
        isDaily = false,
        hasKids = hasKids,
    )

/** Icon-Farbe passend zu Dark- und Lightmode (`tokens.css` `--ic-*`, gedämpft). */
fun iconColorTint(colorName: String, c: ImpalaColors, fallback: Color = c.text2): Color = when (colorName) {
    "accent" -> c.accent
    "blue" -> if (c.isDark) Color(0xFF7DA6D6) else Color(0xFF3B6EA5)
    "violet" -> if (c.isDark) Color(0xFFA693C9) else Color(0xFF6D5994)
    "green" -> if (c.isDark) Color(0xFF7CB38E) else Color(0xFF3D7A55)
    "orange" -> if (c.isDark) Color(0xFFD49A6A) else Color(0xFFB06A36)
    "red" -> if (c.isDark) Color(0xFFCF8282) else Color(0xFFA64D4D)
    "teal" -> if (c.isDark) Color(0xFF72B0AD) else Color(0xFF367A78)
    else -> fallback
}

/** Symbol einer Seite (aufgelöst über den Rust-Kern). */
fun pageIconRes(page: PageSummary, isDb: Boolean = false, hasKids: Boolean = false): Int =
    iconDrawable(resolvedPageIcon(page, isDb, hasKids).name)

/** Farbe des Seiten-Symbols (Fallback: Standard-Textfarbe). */
fun pageIconTint(
    page: PageSummary,
    c: ImpalaColors,
    isDb: Boolean = false,
    hasKids: Boolean = false,
    fallback: Color = c.text2,
): Color = iconColorTint(resolvedPageIcon(page, isDb, hasKids).color, c, fallback)

private val DATE_FORMAT = DateTimeFormatter.ofPattern("dd.MM.yy", Locale.GERMAN)
private val DATE_TIME_FORMAT = DateTimeFormatter.ofPattern("d. MMM yyyy, HH:mm", Locale.GERMAN)

/** Datum in Ortszeit (wie `U.fmtDate`); unlesbare Werte ergeben einen leeren Text. */
fun formatDate(iso: String): String =
    runCatching { DATE_FORMAT.format(Instant.parse(iso).atZone(ZoneId.systemDefault())) }.getOrDefault("")

/** Datum mit Uhrzeit (Seitenverlauf). */
fun formatDateTime(iso: String): String =
    runCatching { DATE_TIME_FORMAT.format(Instant.parse(iso).atZone(ZoneId.systemDefault())) }.getOrDefault("")
