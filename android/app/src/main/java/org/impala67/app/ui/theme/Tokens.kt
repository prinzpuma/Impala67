package org.impala67.app.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Design-Tokens der PWA (web/css/variables.css, `body.light` in web/styles.css). Die Namen folgen den
 * CSS-Variablen, damit Bildschirme 1:1 aus dem Web-CSS übertragen werden können.
 */
@Immutable
data class ImpalaColors(
    val isDark: Boolean,
    /** --panel-solid: Grundfläche der Ansichten und Karten. */
    val panel: Color,
    val bg0: Color,
    val sidebar: Color,
    val menu: Color,
    val bubble: Color,
    val text: Color,
    val text2: Color,
    val accent: Color,
    val onAccent: Color,
    val danger: Color,
    val success: Color,
    val warn: Color,
    val surfaceSubtle: Color,
    val surface: Color,
    val surfaceHover: Color,
    val surfaceActive: Color,
    val edgeSoft: Color,
    val edge: Color,
    /** Hinweisleiste (.hv-alert): Text und Fläche. */
    val alertText: Color,
    val alertBg: Color,
    /** Papierfarbe der Heft-Vorschau (.hv-prev.heft). */
    val paper: Color = Color(0xFFFBF9F4),
    /** Text-Vorschau im Dunkeln (#222), hell wie die Fläche. */
    val previewBg: Color,
) {
    /** --b-tint / -2 / -3: Akzent 9 / 16 / 24 % über der Fläche. */
    val tint get() = accent.copy(alpha = 0.09f)
    val tint2 get() = accent.copy(alpha = 0.16f)
    val tint3 get() = accent.copy(alpha = 0.24f)
    /** --accent-border */
    val accentBorder get() = accent.copy(alpha = if (isDark) 0.25f else 0.36f)
    /** --b-hover-bg: 4 % Text über der Fläche. */
    val hoverBg get() = text.copy(alpha = 0.04f).compositeOver(panel)
    /** Erfolg 12 % über der Fläche (.hv-cards.done). */
    val successPanel get() = success.copy(alpha = 0.12f).compositeOver(panel)
}

private fun white(a: Float) = Color.White.copy(alpha = a)
private fun tint(rgb: Long, a: Float) = Color(rgb).copy(alpha = a)

/**
 * Dunkel-Stile der PWA (`tokens.css` Abschnitt 2b, `impala67DarkStyle`), Standard: Graphit.
 */
// funktion: design.dunkel-stil
enum class DarkStyle(val label: String) {
    GRAPHIT("Graphit"),
    OLED("OLED"),
    SCHIEFER("Schiefer"),
    CHARCOAL("Charcoal"),
    WALD("Wald"),
    NACHT("Nachtviolett"),
}

// funktion: design.leseschrift-papier
val DarkColors = ImpalaColors(
    isDark = true,
    panel = Color(0xFF1A1C20),
    bg0 = Color(0xFF0C0D0F),
    sidebar = Color(0xFF131518),
    menu = Color(0xFF23262C),
    bubble = Color(0xFF262A31),
    text = tint(0xFFF3F5F8, 0.94f),
    text2 = tint(0xFFCDD4DE, 0.66f),
    accent = Color(0xFF5CA2F6),
    onAccent = Color(0xFF0F1114),
    danger = Color(0xFFEE7066),
    success = Color(0xFF4ACA80),
    warn = Color(0xFFE8C65A),
    surfaceSubtle = white(0.04f),
    surface = white(0.055f),
    surfaceHover = white(0.08f),
    surfaceActive = white(0.14f),
    edgeSoft = white(0.09f),
    edge = white(0.17f),
    alertText = Color(0xFFE8C65A),
    alertBg = Color(0xFFE8C65A).copy(alpha = 0.14f),
    previewBg = Color(0xFF222222),
)

/** Farbpalette für den gewählten Dunkel-Stil (`tokens.css` 2b). */
fun darkColorsFor(style: DarkStyle): ImpalaColors = when (style) {
    DarkStyle.GRAPHIT -> DarkColors
    DarkStyle.OLED -> DarkColors.copy(
        bg0 = Color(0xFF050506),
        sidebar = Color(0xFF0C0C0E),
        panel = Color(0xFF141417),
        menu = Color(0xFF1E1E23),
        bubble = Color(0xFF222228),
        text = tint(0xFFF7F7FA, 0.95f),
        text2 = tint(0xFFC6C6D2, 0.65f),
        surfaceSubtle = white(0.045f),
        surface = white(0.06f),
        surfaceHover = white(0.085f),
        surfaceActive = white(0.15f),
        edgeSoft = white(0.10f),
        edge = white(0.19f),
    )
    DarkStyle.SCHIEFER -> DarkColors.copy(
        bg0 = Color(0xFF090D14),
        sidebar = Color(0xFF0F1520),
        panel = Color(0xFF161D29),
        menu = Color(0xFF1F293A),
        bubble = Color(0xFF222D3F),
        text = tint(0xFFEEF3FA, 0.94f),
        text2 = tint(0xFFBAC7DA, 0.68f),
        surfaceSubtle = tint(0xFFBED7FF, 0.04f),
        surface = tint(0xFFBED7FF, 0.055f),
        surfaceHover = tint(0xFFBED7FF, 0.08f),
        surfaceActive = tint(0xFFBED7FF, 0.15f),
        edgeSoft = tint(0xFFBED4F5, 0.10f),
        edge = tint(0xFFBED4F5, 0.19f),
    )
    DarkStyle.CHARCOAL -> DarkColors.copy(
        bg0 = Color(0xFF0F0E0D),
        sidebar = Color(0xFF161514),
        panel = Color(0xFF1E1D1B),
        menu = Color(0xFF282623),
        bubble = Color(0xFF2C2A26),
        text = tint(0xFFF6F4F0, 0.94f),
        text2 = tint(0xFFE0DBD2, 0.66f),
        surfaceSubtle = tint(0xFFFFFAF2, 0.04f),
        surface = tint(0xFFFFFAF2, 0.055f),
        surfaceHover = tint(0xFFFFFAF2, 0.08f),
        surfaceActive = tint(0xFFFFFAF2, 0.14f),
        edgeSoft = tint(0xFFFFF8EE, 0.09f),
        edge = tint(0xFFFFF8EE, 0.17f),
    )
    DarkStyle.WALD -> DarkColors.copy(
        bg0 = Color(0xFF090E0C),
        sidebar = Color(0xFF101714),
        panel = Color(0xFF16201C),
        menu = Color(0xFF1F2D28),
        bubble = Color(0xFF23332D),
        text = tint(0xFFEEF6F2, 0.94f),
        text2 = tint(0xFFBAD2C6, 0.68f),
        surfaceSubtle = tint(0xFFBEF0D7, 0.04f),
        surface = tint(0xFFBEF0D7, 0.055f),
        surfaceHover = tint(0xFFBEF0D7, 0.08f),
        surfaceActive = tint(0xFFBEF0D7, 0.15f),
        edgeSoft = tint(0xFFBEEBD4, 0.10f),
        edge = tint(0xFFBEEBD4, 0.19f),
    )
    DarkStyle.NACHT -> DarkColors.copy(
        bg0 = Color(0xFF0D0B14),
        sidebar = Color(0xFF14111F),
        panel = Color(0xFF1C182A),
        menu = Color(0xFF27223A),
        bubble = Color(0xFF2C2642),
        text = tint(0xFFF2EFFA, 0.94f),
        text2 = tint(0xFFC6BEDE, 0.68f),
        surfaceSubtle = tint(0xFFD7C8FF, 0.04f),
        surface = tint(0xFFD7C8FF, 0.055f),
        surfaceHover = tint(0xFFD7C8FF, 0.08f),
        surfaceActive = tint(0xFFD7C8FF, 0.15f),
        edgeSoft = tint(0xFFD2C6F8, 0.10f),
        edge = tint(0xFFD2C6F8, 0.19f),
    )
}

val LightColors = ImpalaColors(
    isDark = false,
    panel = Color(0xFFFFFFFF),
    bg0 = Color(0xFFE4E1DA),
    sidebar = Color(0xFFEFEDE8),
    menu = Color(0xFFFFFFFF),
    bubble = Color(0xFF2668B0).copy(alpha = 0.10f).compositeOver(Color(0xFFFFFFFF)),
    text = Color(0xFF1D1C1A),
    text2 = Color(0xFF5F5D57),
    accent = Color(0xFF2668B0),
    onAccent = Color.White,
    danger = Color(0xFFB8322D),
    success = Color(0xFF34784E),
    warn = Color(0xFFC58A14),
    surfaceSubtle = tint(0xFF3C321E, 0.04f),
    surface = tint(0xFF3C321E, 0.06f),
    surfaceHover = tint(0xFF3C321E, 0.08f),
    surfaceActive = tint(0xFF3C321E, 0.14f),
    edgeSoft = tint(0xFF3C321E, 0.11f),
    edge = tint(0xFF3C321E, 0.20f),
    alertText = Color(0xFF8A6412),
    alertBg = Color(0xFFF8EECF),
    previewBg = Color(0xFFFFFFFF),
)

/** --space-*: 8-px-Raster mit Halbschritten. */
object Space {
    val s1 = 4.dp
    val s1_5 = 6.dp
    val s2 = 8.dp
    val s3 = 12.dp
    val s4 = 16.dp
    val s5 = 20.dp
    val s6 = 24.dp
    val s8 = 32.dp
}

/** --radius-*. Pillen nutzen CircleShape. */
object Radius {
    val xs = 6.dp
    val sm = 10.dp
    val md = 12.dp
    val lg = 16.dp
    val xl = 22.dp
}

/** --text-*. */
object TextSize {
    val xs3 = 10.sp
    val xs2 = 11.sp
    val xs = 12.sp
    val sm = 13.sp
    val base = 14.sp
    val md = 15.sp
    val lg = 20.sp
    val xl = 30.sp
}

val LocalImpalaColors = staticCompositionLocalOf { DarkColors }
