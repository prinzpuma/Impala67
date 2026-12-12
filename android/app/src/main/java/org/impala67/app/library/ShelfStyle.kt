package org.impala67.app.library

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.impala67.app.ui.theme.Impala
import kotlin.math.max

/** Farben und Maße des GoodNotes-Regals (`web/css/shelf.css` & `tokens.css`). */
object ShelfColors {
    val woodTop: Color @Composable get() = lerp(Impala.colors.panel, Impala.colors.text, 0.14f)
    val wood: Color @Composable get() = lerp(Impala.colors.panel, Impala.colors.text, 0.08f)
    val ink: Color @Composable get() = Impala.colors.text
    val glass = Color(0xFF0F1013).copy(alpha = 0.58f)
    val cream = Color(0xFFFBF7EE)
    val ledge: Dp = 10.dp
}

/** Maße des Regals je Breite (`shelf.css`: schmal ≤ 600, standard, breit ≥ 1800). */
class ShelfMetrics(widthDp: Float, compact: Boolean = false) {
    val narrow = widthDp > 0f && widthDp < 600f
    private val extraWide = widthDp >= 1800f
    val book: Dp = when {
        narrow -> 176.dp
        extraWide -> 268.dp
        else -> 244.dp
    }
    val folder: Dp = when {
        narrow -> 108.dp
        extraWide -> 168.dp
        else -> 152.dp
    }
    val row: Dp = when {
        narrow -> 244.dp
        extraWide -> 340.dp
        else -> 314.dp
    }
    val rowGap: Dp = (when {
        narrow -> 20.dp
        extraWide -> 36.dp
        else -> 32.dp
    } - if (compact) 6.dp else 0.dp).coerceAtLeast(12.dp)
    val gap: Dp = (when {
        narrow -> 16.dp
        extraWide -> 36.dp
        else -> 32.dp
    } - if (compact) 4.dp else 0.dp).coerceAtLeast(12.dp)
    val columns: Int
    val cell: Dp

    init {
        val minCell = when {
            narrow -> 104f
            extraWide -> 194f
            else -> 176f
        }
        val avail = max(widthDp, minCell)
        val g = gap.value
        columns = max(1, ((avail + g) / (minCell + g)).toInt())
        cell = ((avail - g * (columns - 1)) / columns).dp
    }
}

/** Ordner-Farbton aus dem Kern-Hash (`folder_tone` in `core/impala-model/src/library.rs`). */
fun folderTone(key: String): Long {
    val tones = longArrayOf(
        0xFF5F7EA1, // sky
        0xFF5A8A70, // mint
        0xFF7B6C94, // lilac
        0xFF9C825A, // sand
        0xFF9C6B6B, // rose
        0xFF646C78, // slate
    )
    var h = 0u
    for (ch in key) h = h * 31u + ch.code.toUInt()
    return tones[(h % tones.size.toUInt()).toInt()]
}

/** Moderner GoodNotes-6 / iPadOS-Ordner mit matter Tiefe und sauberer Lasche (ohne Namensschild). */
@Composable
fun FolderVisual(tone: Long, modifier: Modifier = Modifier) {
    val isDark = Impala.colors.isDark
    val base = Color(tone)
    val back = lerp(Color(0xFF0F131A), base, 0.74f)
    val frontTop = lerp(Color.White, base, 0.88f)
    val shadowColor = if (isDark) Color.Black.copy(alpha = 0.36f) else Color(0xFF282014).copy(alpha = 0.20f)
    val backShape = RoundedCornerShape(topStart = 6.dp, topEnd = 14.dp, bottomEnd = 14.dp, bottomStart = 14.dp)
    val tabShape = RoundedCornerShape(topStart = 10.dp, topEnd = 12.dp)
    val frontShape = RoundedCornerShape(topStart = 10.dp, topEnd = 14.dp, bottomEnd = 14.dp, bottomStart = 14.dp)

    BoxWithConstraints(modifier) {
        val w = maxWidth
        // Lasche oben links
        Box(Modifier.padding(top = 4.dp).width(w * 0.42f).height(22.dp).clip(tabShape).background(back))
        // Rückwand ab 16 dp
        Box(
            Modifier.padding(top = 16.dp).fillMaxSize()
                .shadow(if (isDark) 10.dp else 7.dp, backShape, ambientColor = shadowColor, spotColor = shadowColor)
                .clip(backShape)
                .background(back),
        )
        // Zarter Schatten oberhalb der Vorderseite
        Box(
            Modifier.padding(top = 24.dp).fillMaxWidth().height(6.dp)
                .background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.16f)))),
        )
        // Vorderseite ab 28 dp (170°-Verlauf + 1-dp-Glanzkante oben)
        Box(Modifier.padding(top = 28.dp).fillMaxSize().clip(frontShape)) {
            Canvas(Modifier.fillMaxSize()) {
                drawRect(
                    brush = Brush.linearGradient(
                        colors = listOf(frontTop, base),
                        start = Offset(size.width * 0.41f, 0f),
                        end = Offset(size.width * 0.59f, size.height),
                    ),
                )
            }
            Box(Modifier.fillMaxWidth().height(1.dp).background(Color.White.copy(alpha = 0.24f)))
        }
    }
}

/** Dezentes Regalbrett unter jeder Zeile (2 dp Oberkante + 8 dp Brett + 10 dp weicher Schatten). */
@Composable
fun ShelfBoard(modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth()) {
        Box(Modifier.fillMaxWidth().height(2.dp).background(ShelfColors.woodTop))
        Box(Modifier.fillMaxWidth().height(ShelfColors.ledge - 2.dp).background(ShelfColors.wood))
        Box(Modifier.fillMaxWidth().height(10.dp).background(Brush.verticalGradient(listOf(Color.Black.copy(alpha = 0.16f), Color.Transparent))))
    }
}

/** Deko am rechten Ende des letzten Bretts (Topfpflanze oder Bücherstapel). */
@Composable
fun ShelfDeco(books: Boolean, modifier: Modifier = Modifier) {
    Canvas(modifier) {
        val sx = size.width / 80f; val sy = size.height / 100f
        if (books) {
            drawRoundRect(Color(0xFF7F98B4), Offset(8 * sx, 84 * sy), Size(64 * sx, 16 * sy), CornerRadius(2.5f * sx))
            drawRect(ShelfColors.cream, Offset(60 * sx, 87 * sy), Size(12 * sx, 10 * sy))
            drawRoundRect(Color(0xFFC48E84), Offset(14 * sx, 69 * sy), Size(54 * sx, 15 * sy), CornerRadius(2.5f * sx))
            drawRect(ShelfColors.cream, Offset(14 * sx, 72 * sy), Size(11 * sx, 9 * sy))
            drawRoundRect(Color(0xFFCFA970), Offset(11 * sx, 56 * sy), Size(52 * sx, 13 * sy), CornerRadius(2.5f * sx))
            drawRect(ShelfColors.cream, Offset(52 * sx, 59 * sy), Size(11 * sx, 7 * sy))
            drawCircle(Color(0xFFC98562), 12 * sx, Offset(38 * sx, 44 * sy))
            drawPath(Path().apply { moveTo(38 * sx, 32 * sy); cubicTo(36 * sx, 24 * sy, 40 * sx, 18 * sy, 46 * sx, 16 * sy); cubicTo(45 * sx, 23 * sy, 43 * sx, 28 * sy, 38 * sx, 32 * sy) }, Color(0xFF6F9A6A))
        } else {
            drawPath(Path().apply { moveTo(40 * sx, 66 * sy); cubicTo(38 * sx, 44 * sy, 26 * sx, 34 * sy, 12 * sx, 30 * sy); cubicTo(14 * sx, 46 * sy, 24 * sx, 58 * sy, 40 * sx, 66 * sy) }, Color(0xFF6F9A6A))
            drawPath(Path().apply { moveTo(40 * sx, 66 * sy); cubicTo(42 * sx, 40 * sy, 54 * sx, 26 * sy, 68 * sx, 22 * sy); cubicTo(68 * sx, 42 * sy, 56 * sx, 58 * sy, 40 * sx, 66 * sy) }, Color(0xFF85B07C))
            drawPath(Path().apply { moveTo(40 * sx, 68 * sy); cubicTo(36 * sx, 48 * sy, 38 * sx, 28 * sy, 42 * sx, 12 * sy); cubicTo(50 * sx, 30 * sy, 48 * sx, 52 * sy, 40 * sx, 68 * sy) }, Color(0xFF5D8A5C))
            drawPath(Path().apply { moveTo(25 * sx, 66 * sy); lineTo(55 * sx, 66 * sy); lineTo(51 * sx, 100 * sy); lineTo(29 * sx, 100 * sy); close() }, Color(0xFFC98562))
            drawRoundRect(Color(0xFFD99A76), Offset(21 * sx, 60 * sy), Size(38 * sx, 9 * sy), CornerRadius(3 * sx))
        }
    }
}
