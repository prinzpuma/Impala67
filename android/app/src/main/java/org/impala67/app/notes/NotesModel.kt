package org.impala67.app.notes

import androidx.compose.ui.graphics.Color
import org.impala67.app.R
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

/** Drawable-Ressource zu einem Symbolnamen aus `web/icons.svg`. */
fun iconDrawable(name: String): Int = when (name) {
    "file" -> R.drawable.ic_i_file
    "notebook" -> R.drawable.ic_i_notebook
    "folder" -> R.drawable.ic_i_folder
    "book" -> R.drawable.ic_i_book
    "book-open" -> R.drawable.ic_i_book_open
    "library" -> R.drawable.ic_i_library
    "graduation" -> R.drawable.ic_i_graduation
    "laptop" -> R.drawable.ic_i_laptop
    "zap" -> R.drawable.ic_i_zap
    "plug" -> R.drawable.ic_i_plug
    "ruler" -> R.drawable.ic_i_ruler
    "flask" -> R.drawable.ic_i_flask
    "atom" -> R.drawable.ic_i_atom
    "layers" -> R.drawable.ic_i_layers
    "gear" -> R.drawable.ic_i_gear
    "magnet" -> R.drawable.ic_i_magnet
    "brain" -> R.drawable.ic_i_brain
    "bulb" -> R.drawable.ic_i_bulb
    "flame" -> R.drawable.ic_i_flame
    "target" -> R.drawable.ic_i_target
    "star" -> R.drawable.ic_i_star
    "sparkles" -> R.drawable.ic_i_sparkles
    "rocket" -> R.drawable.ic_i_rocket
    "cards" -> R.drawable.ic_i_cards
    "calendar" -> R.drawable.ic_i_calendar
    "clock" -> R.drawable.ic_i_clock
    "chart" -> R.drawable.ic_i_chart
    "trending-up" -> R.drawable.ic_i_trending_up
    "grid" -> R.drawable.ic_i_grid
    "link" -> R.drawable.ic_i_link
    "film" -> R.drawable.ic_i_film
    "headphones" -> R.drawable.ic_i_headphones
    "camera" -> R.drawable.ic_i_camera
    "cart" -> R.drawable.ic_i_cart
    "battery-low" -> R.drawable.ic_i_battery_low
    "pin" -> R.drawable.ic_i_pin
    "lock" -> R.drawable.ic_i_lock
    "coffee" -> R.drawable.ic_i_coffee
    "sprout" -> R.drawable.ic_i_sprout
    "mountain" -> R.drawable.ic_i_mountain
    "party" -> R.drawable.ic_i_party
    "palette" -> R.drawable.ic_i_palette
    "gamepad" -> R.drawable.ic_i_gamepad
    "hand" -> R.drawable.ic_i_hand
    else -> R.drawable.ic_i_note
}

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
