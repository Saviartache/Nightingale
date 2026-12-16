package io.github.saviartache.nightingale.ui

import androidx.compose.foundation.IndicationNodeFactory
import androidx.compose.foundation.interaction.FocusInteraction
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.runtime.State
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.inset
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.node.DelegatableNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch

// Keep the full touch target without painting its bounds on pointer hover.
internal data class ButtonFeedback(private val accent: Color, private val keyboard: State<Boolean>) : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode = FeedbackNode(interactionSource)

    private inner class FeedbackNode(
        private val source: InteractionSource,
    ) : Modifier.Node(), DrawModifierNode {
        private var pressed = false
        private var focused = false

        override fun onAttach() {
            pressed = false
            focused = false
            coroutineScope.launch(start = CoroutineStart.UNDISPATCHED) {
                source.interactions.collect { event ->
                    when (event) {
                        is PressInteraction.Press -> pressed = true
                        is PressInteraction.Release, is PressInteraction.Cancel -> pressed = false
                        is FocusInteraction.Focus -> focused = true
                        is FocusInteraction.Unfocus -> focused = false
                        else -> return@collect
                    }
                    invalidateDraw()
                }
            }
        }

        override fun ContentDrawScope.draw() {
            if (pressed) {
                val factor = 1f - minOf(.04f, 3.dp.toPx() / size.maxDimension)
                scale(factor) { this@draw.drawContent() }
            } else {
                drawContent()
            }
            // A transitioning drawer can focus a control before it has a size.
            if (focused && keyboard.value && size.minDimension > 2.dp.toPx()) {
                inset(1.dp.toPx()) {
                    drawRoundRect(accent, cornerRadius = CornerRadius(4.dp.toPx()), style = Stroke(2.dp.toPx()))
                }
            }
        }
    }
}
