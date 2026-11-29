package dev.mandopc.ui

import android.graphics.Paint
import android.graphics.RectF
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import dev.mandopc.DragMode
import dev.mandopc.Gesture
import dev.mandopc.MandoViewModel
import dev.mandopc.net.MouseButton
import kotlin.math.max
import kotlin.math.min

/** Donde queda la imagen del PC dentro de la vista, en pixeles. */
private fun pictureRect(model: MandoViewModel, view: IntSize): Rect {
    val ratio = model.screen?.let { it.height.toFloat() / it.width } ?: 0.5625f
    val width = min(view.width.toFloat(), view.height / ratio) * model.zoom
    val height = width * ratio
    val maxX = max(0f, width - view.width) / 2
    val maxY = max(0f, height - view.height) / 2
    val x = (view.width - width) / 2 + model.pan.x.coerceIn(-maxX, maxX)
    val y = (view.height - height) / 2 + model.pan.y.coerceIn(-maxY, maxY)
    return Rect(x, y, x + width, y + height)
}

/** Desplaza la vista sin perder la imagen. */
private fun moveView(model: MandoViewModel, view: IntSize, pan: Offset) {
    model.pan = pan
    val rect = pictureRect(model, view)
    model.pan = Offset(rect.center.x - view.width / 2f, rect.center.y - view.height / 2f)
}

@Composable
fun ScreenTab(model: MandoViewModel, horizontal: Boolean) {
    val gap = Arrangement.spacedBy(8.dp)
    if (horizontal) {
        Row(Modifier.fillMaxSize(), gap) {
            RemoteView(model, Modifier.weight(1f).fillMaxHeight())
            Column(Modifier.width(220.dp).fillMaxHeight(), Arrangement.spacedBy(8.dp, Alignment.CenterVertically)) {
                for (row in screenButtons(model).chunked(2)) {
                    Row(Modifier.fillMaxWidth().weight(1f, fill = false).height(64.dp), gap) {
                        for (button in row) button(Modifier.weight(1f).fillMaxHeight())
                    }
                }
            }
        }
    } else {
        Column(Modifier.fillMaxSize(), gap) {
            RemoteView(model, Modifier.weight(1f).fillMaxWidth())
            for (row in screenButtons(model).chunked(3)) {
                Row(Modifier.fillMaxWidth().height(56.dp), gap) {
                    for (button in row) button(Modifier.weight(1f).fillMaxHeight())
                }
            }
        }
    }
}

private fun screenButtons(model: MandoViewModel): List<@Composable (Modifier) -> Unit> {
    val modes = listOf(DragMode.PAN to "Mover vista", DragMode.DRAG to "Arrastrar", DragMode.WHEEL to "Rueda")
    val buttons = ArrayList<@Composable (Modifier) -> Unit>()
    for ((mode, label) in modes) {
        buttons.add { modifier -> Key(label, modifier, selected = model.dragMode == mode) { model.dragMode = mode } }
    }
    buttons.add { modifier ->
        Key(listOf("Fluida", "Normal", "Nítida")[model.settings.quality], modifier) { model.nextQuality() }
    }
    if (model.monitors > 1) {
        buttons.add { modifier -> Key("Monitor ${model.monitor + 1}", modifier) { model.nextMonitor() } }
    }
    buttons.add { modifier -> Key("Ajustar", modifier) { model.resetZoom() } }
    return buttons
}

@Composable
private fun RemoteView(model: MandoViewModel, modifier: Modifier) {
    var view by remember { mutableStateOf(IntSize.Zero) }
    val density = LocalDensity.current.density
    val haptic = rememberHaptic()
    val held = remember { booleanArrayOf(false) }
    val dragging = remember { booleanArrayOf(false) }
    val paint = remember { Paint(Paint.FILTER_BITMAP_FLAG) }

    /** Posicion dentro de la imagen, de 0 a 1, o null si cae fuera. */
    fun inside(position: Offset): Offset? {
        val rect = pictureRect(model, view)
        if (model.screen == null || rect.width <= 0 || !rect.contains(position)) return null
        return Offset((position.x - rect.left) / rect.width, (position.y - rect.top) / rect.height)
    }

    Box(
        modifier
            .clip(RoundedCornerShape(20.dp))
            .background(Color.Black)
            .onSizeChanged { view = it }
            .gestures { gesture, position ->
                when (gesture) {
                    Gesture.Tap, Gesture.TwoFingerTap, Gesture.LongPress -> inside(position)?.let {
                        if (gesture != Gesture.Tap) haptic()
                        model.point(it.x, it.y)
                        model.click(if (gesture == Gesture.Tap) MouseButton.LEFT else MouseButton.RIGHT)
                    }
                    is Gesture.DragStart -> {
                        val point = inside(position)
                        dragging[0] = point != null
                        if (point != null && model.dragMode == DragMode.DRAG) {
                            model.point(point.x, point.y)
                            model.hold(MouseButton.LEFT, true)
                            held[0] = true
                        }
                    }
                    is Gesture.Drag -> when (model.dragMode) {
                        DragMode.PAN -> moveView(
                            model, view, model.pan + Offset(gesture.dx * density, gesture.dy * density))
                        DragMode.DRAG -> if (held[0]) inside(position)?.let { model.point(it.x, it.y) }
                        DragMode.WHEEL -> if (dragging[0]) model.scroll(gesture.dx, gesture.dy)
                    }
                    Gesture.DragEnd -> if (held[0]) {
                        held[0] = false
                        model.hold(MouseButton.LEFT, false)
                    }
                    is Gesture.TwoFingers -> {
                        val old = model.zoom
                        val new = (old * gesture.zoom).coerceIn(1f, 6f)
                        val factor = new / old
                        val middle = Offset(
                            gesture.x * density - view.width / 2f, gesture.y * density - view.height / 2f)
                        val before = middle - Offset(gesture.dx * density, gesture.dy * density)
                        // El punto entre los dedos se queda bajo los dedos.
                        val pan = middle - (before - model.pan) * factor
                        model.zoom = new
                        moveView(model, view, pan)
                    }
                }
            }
            .semantics { contentDescription = "Vista en vivo del PC" },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.fillMaxSize()) {
            // Leerlo aqui hace que se vuelva a pintar con cada fotograma.
            model.picture
            val bitmap = model.screen ?: return@Canvas
            val rect = pictureRect(model, view)
            drawIntoCanvas {
                it.nativeCanvas.drawBitmap(bitmap, null, RectF(rect.left, rect.top, rect.right, rect.bottom), paint)
            }
            model.cursor?.let { cursor ->
                val x = rect.left + rect.width * cursor.x
                val y = rect.top + rect.height * cursor.y
                val unit = 1.dp.toPx()
                val arrow = Path().apply {
                    moveTo(x, y)
                    for ((dx, dy) in listOf(0 to 17, 4 to 13, 7 to 20, 10 to 19, 7 to 12, 12 to 12)) {
                        lineTo(x + dx * unit, y + dy * unit)
                    }
                    close()
                }
                drawPath(arrow, Color.White)
                drawPath(arrow, Color.Black, style = Stroke(unit))
            }
        }
        // `picture` tambien actualiza este aviso.
        if (model.picture >= 0 && model.screen == null) Text("Cargando pantalla…", color = Palette.muted)
    }
}
