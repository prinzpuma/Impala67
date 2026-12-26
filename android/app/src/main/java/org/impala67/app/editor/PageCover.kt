package org.impala67.app.editor

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.library.CoverImage
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize

/**
 * Cover-Banner einer Notiz wie `.page-cover` der PWA (`web/css/page.css`) und `NoteCover` auf dem iPad:
 * Muster (`cover`) oder eigenes Bild (`coverImg`). Tippen oder „Cover ändern“ öffnet den Cover-Dialog.
 */
// funktion: editor.cover
@Composable
internal fun PageCoverBanner(
    store: ImpalaStore,
    cover: String,
    coverImg: String?,
    onChange: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = Impala.colors
    val shape = RoundedCornerShape(Radius.lg)
    Box(
        modifier
            .fillMaxWidth()
            .height(180.dp)
            .clip(shape)
            .background(c.surfaceHover)
            .border(1.dp, Color.White.copy(alpha = 0.08f), shape)
            .semantics { contentDescription = "Cover" }
            .clickable(role = Role.Button, onClickLabel = "Cover ändern", onClick = onChange),
    ) {
        if (coverImg != null) {
            CoverImage(store, coverImg, Modifier.fillMaxSize())
        } else {
            PageCoverArt(cover, Modifier.fillMaxSize())
        }
        Row(
            Modifier
                .align(Alignment.BottomEnd)
                .padding(Space.s2)
                .clip(CircleShape)
                .background(Color.Black.copy(alpha = 0.48f))
                .clickable(role = Role.Button, onClick = onChange)
                .padding(horizontal = 10.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.s1_5),
        ) {
            Icon(
                painterResource(R.drawable.ic_i_image),
                contentDescription = null,
                modifier = Modifier.size(13.dp),
                tint = Color.White,
            )
            Text(
                "Cover ändern",
                color = Color.White,
                fontSize = TextSize.xs,
                fontWeight = FontWeight.SemiBold,
            )
        }
    }
}

/** Die Cover-Muster der PWA (`.cover-*` in `web/css/page.css` + `web/css/tokens.css`). */
@Composable
internal fun PageCoverArt(name: String, modifier: Modifier = Modifier) {
    val accent = Impala.colors.accent
    Canvas(modifier) {
        val w = size.width
        val h = size.height
        if (w <= 0f || h <= 0f) return@Canvas
        when (name) {
            "sunset", "ocean", "forest", "grape" -> {
                val (c1, c2) = coverPresetPair(name)
                drawRect(
                    brush = Brush.linearGradient(
                        colors = listOf(c1, c2),
                        start = Offset(w * 0.2f, 0f),
                        end = Offset(w * 0.8f, h),
                    ),
                )
                val step = 5.dp.toPx()
                val stripe = Color.White.copy(alpha = 0.035f)
                val stroke = 2.dp.toPx()
                var x = -h
                while (x < w) {
                    drawLine(stripe, Offset(x, h), Offset(x + h, 0f), strokeWidth = stroke)
                    x += step
                }
            }
            "aurora" -> {
                val base = lerp(Color(0xFF10121C), accent, 0.22f)
                drawRect(base)
                drawRect(
                    brush = Brush.radialGradient(
                        colors = listOf(accent, Color.Transparent),
                        center = Offset(w * 0.15f, h * 0.2f),
                        radius = (maxOf(w, h) * 0.62f).coerceAtLeast(1f),
                    ),
                )
                drawRect(
                    brush = Brush.radialGradient(
                        colors = listOf(lerp(Color(0xFFFF8FB1), accent, 0.45f).copy(alpha = 0.8f), Color.Transparent),
                        center = Offset(w * 0.82f, h * 0.25f),
                        radius = (maxOf(w, h) * 0.55f).coerceAtLeast(1f),
                    ),
                )
                drawRect(
                    brush = Brush.radialGradient(
                        colors = listOf(lerp(Color(0xFF5EEAD4), accent, 0.40f).copy(alpha = 0.7f), Color.Transparent),
                        center = Offset(w * 0.55f, h * 1.1f),
                        radius = (maxOf(w, h) * 0.65f).coerceAtLeast(1f),
                    ),
                )
            }
            "karo", "linien", "punkte" -> {
                drawRect(lerp(Color(0xFF121722), accent, 0.28f))
                val ink = Color.White.copy(alpha = if (name == "punkte") 0.16f else 0.09f)
                when (name) {
                    "karo" -> {
                        val step = 14.dp.toPx()
                        val stroke = 1.dp.toPx()
                        var x = 0f
                        while (x <= w) {
                            drawLine(ink, Offset(x, 0f), Offset(x, h), strokeWidth = stroke)
                            x += step
                        }
                        var y = 0f
                        while (y <= h) {
                            drawLine(ink, Offset(0f, y), Offset(w, y), strokeWidth = stroke)
                            y += step
                        }
                    }
                    "linien" -> {
                        val step = 18.dp.toPx()
                        val stroke = 1.dp.toPx()
                        var y = 17.dp.toPx()
                        while (y <= h) {
                            drawLine(ink, Offset(0f, y), Offset(w, y), strokeWidth = stroke)
                            y += step
                        }
                    }
                    else -> {
                        val step = 14.dp.toPx()
                        val r = 1.2.dp.toPx()
                        var y = step / 2f
                        while (y <= h) {
                            var x = step / 2f
                            while (x <= w) {
                                drawCircle(ink, radius = r, center = Offset(x, y))
                                x += step
                            }
                            y += step
                        }
                    }
                }
                drawRect(color = accent, topLeft = Offset.Zero, size = Size(6.dp.toPx(), h))
            }
            else -> {
                // „mono“: dunkler Marmor-Karton mit feinen Sprenkeln.
                drawRect(Color(0xFF1F1D1B))
                var state = 67L
                val count = ((w / density) * (h / density) / 140f).toInt().coerceIn(80, 400)
                val speckle = Color.White.copy(alpha = 0.09f)
                repeat(count) {
                    state = state * 6364136223846793005L + 1442695040888963407L
                    val ux = ((state ushr 33) and 0x7FFFL).toFloat() / 32767f
                    state = state * 6364136223846793005L + 1442695040888963407L
                    val uy = ((state ushr 33) and 0x7FFFL).toFloat() / 32767f
                    state = state * 6364136223846793005L + 1442695040888963407L
                    val ur = ((state ushr 33) and 0x7FFFL).toFloat() / 32767f
                    drawCircle(
                        color = speckle,
                        radius = (0.4f + ur * 0.9f).dp.toPx(),
                        center = Offset(ux * w, uy * h),
                    )
                }
                drawRect(
                    brush = Brush.radialGradient(
                        colors = listOf(Color.White.copy(alpha = 0.05f), Color.Transparent),
                        center = Offset(w * 0.3f, h * 0.7f),
                        radius = (maxOf(w, h) * 0.4f).coerceAtLeast(1f),
                    ),
                )
                drawRect(
                    brush = Brush.radialGradient(
                        colors = listOf(Color.White.copy(alpha = 0.045f), Color.Transparent),
                        center = Offset(w * 0.75f, h * 0.25f),
                        radius = (maxOf(w, h) * 0.34f).coerceAtLeast(1f),
                    ),
                )
            }
        }
    }
}

private fun coverPresetPair(name: String): Pair<Color, Color> = when (name) {
    "sunset" -> Color(0xFFC48467) to Color(0xFF9D5A41)
    "ocean" -> Color(0xFF4F6D93) to Color(0xFF2F4668)
    "forest" -> Color(0xFF8BA67C) to Color(0xFF5D7A55)
    else -> Color(0xFF9A6B8C) to Color(0xFF6C4461)
}
