package dev.mandopc.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.mandopc.Gesture
import dev.mandopc.MandoViewModel
import dev.mandopc.net.MouseButton
import kotlin.math.abs

@Composable
fun MouseTab(model: MandoViewModel, horizontal: Boolean) {
    val left = model.settings.wheelOnLeft
    val gap = Arrangement.spacedBy(10.dp)
    if (horizontal) {
        // Los botones van al lado contrario de la rueda.
        Row(Modifier.fillMaxSize(), gap) {
            val buttons: @Composable () -> Unit = { SideButtons(model, left) }
            if (!left) buttons()
            PadAndWheel(model, Modifier.weight(1f).fillMaxHeight())
            if (left) buttons()
        }
    } else {
        Column(Modifier.fillMaxSize(), gap) {
            PadAndWheel(model, Modifier.weight(1f).fillMaxWidth())
            Row(Modifier.fillMaxWidth().height(150.dp), gap, Alignment.Bottom) {
                Key("Izquierdo", Modifier.weight(1f).fillMaxHeight(), color = Palette.accent, ink = Palette.background,
                    shape = RoundedCornerShape(24.dp, 24.dp, 24.dp, 75.dp), size = 17.sp) {
                    model.click(MouseButton.LEFT)
                }
                Key("Medio", Modifier.width(84.dp).height(96.dp), shape = RoundedCornerShape(24.dp)) {
                    model.click(MouseButton.MIDDLE)
                }
                Key("Derecho", Modifier.weight(1f).fillMaxHeight(),
                    shape = RoundedCornerShape(24.dp, 24.dp, 75.dp, 24.dp), size = 17.sp) {
                    model.click(MouseButton.RIGHT)
                }
            }
        }
    }
}

@Composable
private fun SideButtons(model: MandoViewModel, mirrored: Boolean) {
    val gap = Arrangement.spacedBy(10.dp)
    Row(Modifier.width(230.dp).fillMaxHeight(), gap) {
        val main: @Composable (Modifier) -> Unit = { modifier ->
            val shape = if (mirrored) RoundedCornerShape(24.dp, 60.dp, 60.dp, 24.dp)
            else RoundedCornerShape(60.dp, 24.dp, 24.dp, 60.dp)
            Key("Izquierdo", modifier, color = Palette.accent, ink = Palette.background, shape = shape, size = 18.sp) {
                model.click(MouseButton.LEFT)
            }
        }
        if (!mirrored) main(Modifier.weight(1f).fillMaxHeight())
        Column(Modifier.width(84.dp).fillMaxHeight(), gap) {
            Key("Derecho", Modifier.fillMaxWidth().weight(1.4f), shape = RoundedCornerShape(24.dp)) {
                model.click(MouseButton.RIGHT)
            }
            Key("Medio", Modifier.fillMaxWidth().weight(1f), shape = RoundedCornerShape(24.dp)) {
                model.click(MouseButton.MIDDLE)
            }
        }
        if (mirrored) main(Modifier.weight(1f).fillMaxHeight())
    }
}

@Composable
private fun PadAndWheel(model: MandoViewModel, modifier: Modifier) {
    val haptic = rememberHaptic()
    // Boton pulsado por un toque y arrastre.
    val held = remember { booleanArrayOf(false) }
    Row(modifier, Arrangement.spacedBy(10.dp)) {
        val pad: @Composable (Modifier) -> Unit = { padModifier ->
            Box(
                padModifier
                    .clip(RoundedCornerShape(32.dp))
                    .background(Palette.panel)
                    .gestures { gesture, _ ->
                        when (gesture) {
                            Gesture.Tap -> if (model.settings.tapClicks) model.click(MouseButton.LEFT)
                            Gesture.TwoFingerTap, Gesture.LongPress -> {
                                haptic()
                                model.click(MouseButton.RIGHT)
                            }
                            is Gesture.DragStart -> if (gesture.afterTap && model.settings.tapClicks) {
                                held[0] = true
                                model.hold(MouseButton.LEFT, true)
                            }
                            is Gesture.Drag -> model.move(gesture.dx, gesture.dy)
                            Gesture.DragEnd -> if (held[0]) {
                                held[0] = false
                                model.hold(MouseButton.LEFT, false)
                            }
                            is Gesture.TwoFingers -> model.scroll(gesture.dx, gesture.dy)
                        }
                    }
                    .semantics { contentDescription = "Panel táctil" },
                contentAlignment = Alignment.Center,
            ) {
                val hint = if (model.settings.tapClicks) {
                    "Toca: clic\nMantén: clic derecho\nToca y arrastra: arrastrar\nDos dedos: desplazar"
                } else {
                    "Mantén: clic derecho\nDos dedos: desplazar"
                }
                Text(hint, color = Palette.muted, textAlign = TextAlign.Center, lineHeight = 24.sp)
            }
        }
        if (model.settings.wheelOnLeft) Wheel(model)
        pad(Modifier.weight(1f).fillMaxHeight())
        if (!model.settings.wheelOnLeft) Wheel(model)
    }
}

/** Rueda vertical: arrastrar desplaza, con un pequeño golpe por cada muesca. */
@Composable
private fun Wheel(model: MandoViewModel) {
    val haptic = rememberHaptic()
    val travelled = remember { floatArrayOf(0f) }
    Canvas(
        Modifier
            .width(64.dp)
            .fillMaxHeight()
            .clip(RoundedCornerShape(32.dp))
            .background(Palette.key)
            .gestures { gesture, _ ->
                val dy = when (gesture) {
                    is Gesture.Drag -> gesture.dy
                    is Gesture.TwoFingers -> gesture.dy
                    else -> return@gestures
                }
                model.scroll(0f, dy)
                travelled[0] += abs(dy)
                if (travelled[0] > 28f) {
                    travelled[0] = 0f
                    haptic()
                }
            }
            .semantics { contentDescription = "Rueda de desplazamiento" },
    ) {
        val center = size.width / 2
        fun arrow(tip: Float, base: Float) {
            val path = Path().apply {
                moveTo(center, tip)
                lineTo(center + 7.dp.toPx(), base)
                lineTo(center - 7.dp.toPx(), base)
                close()
            }
            drawPath(path, Palette.muted)
        }
        arrow(22.dp.toPx(), 32.dp.toPx())
        arrow(size.height - 22.dp.toPx(), size.height - 32.dp.toPx())
        val step = 14.dp.toPx()
        val count = ((size.height - 120.dp.toPx()) / step).toInt().coerceIn(0, 17)
        val top = (size.height - (count - 1) * step) / 2
        for (index in 0 until count) {
            drawRoundRect(
                if (abs(index - (count - 1) / 2f) < 3) Palette.accent else Palette.notch,
                Offset(center - 15.dp.toPx(), top + index * step - 2.dp.toPx()),
                Size(30.dp.toPx(), 4.dp.toPx()),
                CornerRadius(3.dp.toPx()),
            )
        }
    }
}
