package io.github.saviartache.nightingale.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection

private val sleeves = listOf(
    listOf(Color(0xFF132056), Color(0xFF539CF4), Color(0xFFFFBBA4)),
    listOf(Color(0xFF611943), Color(0xFFFF7847), Color(0xFFFFEDB1)),
    listOf(Color(0xFF0B4A61), Color(0xFF3BBAAB), Color(0xFFD8FFC7)),
    listOf(Color(0xFF462658), Color(0xFF9E66CD), Color(0xFFFCC7DD)),
    listOf(Color(0xFF243E37), Color(0xFF639451), Color(0xFFFFDB7A)),
    listOf(Color(0xFF19142B), Color(0xFF553DAE), Color(0xFFFF667D)),
    listOf(Color(0xFF551830), Color(0xFFE9526C), Color(0xFFFFDF94)),
    listOf(Color(0xFF19384D), Color(0xFF498B98), Color(0xFFC1E1DD)),
)

@Composable
internal fun coverBitmap(path: String, large: Boolean): ImageBitmap? {
    val index = path.toIntOrNull()?.takeIf { it in sleeves.indices } ?: return null
    return remember(index, large) {
        val side = if (large) 768 else 128
        val image = ImageBitmap(side, side)
        val bounds = Size(side.toFloat(), side.toFloat())
        CanvasDrawScope().draw(Density(1f), LayoutDirection.Ltr, Canvas(image), bounds) {
            val palette = sleeves[index]
            drawRect(Brush.verticalGradient(palette))
            val sun = Offset(size.width * if (index % 2 == 0) .68f else .32f, size.height * .36f)
            drawCircle(palette.last(), size.width * .15f, sun)
            when (index % 3) {
                0 -> hills(palette)
                1 -> repeat(9) {
                    drawCircle(palette.first(), size.width * (.3f + it * .055f), sun,
                        alpha = .85f, style = Stroke(size.width * (.006f + it * .004f)))
                }
                else -> repeat(6) {
                    val x = size.width * it / 6
                    drawLine(palette.first(), Offset(x, size.height), Offset(x + size.width * .35f,
                        size.height * (.36f + it * .09f)), size.width * .09f)
                }
            }
        }
        image
    }
}

private fun DrawScope.hills(palette: List<Color>) {
    val s = size.width
    repeat(4) { layer ->
        val y = s * (.56f + layer * .1f)
        val delta = if (layer % 2 == 0) .22f * s else -.22f * s
        val ridge = Path().apply {
            moveTo(0f, y)
            cubicTo(s * .4f, y + delta, s * .6f, y - delta, s, y - s * .05f)
            lineTo(s, s)
            lineTo(0f, s)
            close()
        }
        drawPath(ridge, palette.first(), alpha = .55f + layer * .15f)
    }
}
