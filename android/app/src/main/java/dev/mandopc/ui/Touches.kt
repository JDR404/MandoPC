package dev.mandopc.ui

import android.os.SystemClock
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import dev.mandopc.Finger
import dev.mandopc.Gesture
import dev.mandopc.GestureRecognizer

/**
 * Entrega los gestos junto con la posicion (px) del primer dedo. Los dedos se miden en dp
 * para que la sensibilidad no dependa de la densidad de la pantalla.
 */
fun Modifier.gestures(onGesture: (Gesture, Offset) -> Unit): Modifier = composed {
    val handler by rememberUpdatedState(onGesture)
    pointerInput(Unit) {
        val recognizer = GestureRecognizer()
        var position = Offset.Zero
        try {
            awaitPointerEventScope {
                var touching = false
                while (true) {
                    // Sin cambios hay que seguir mirando el reloj para la pulsacion larga.
                    val event = if (touching) withTimeoutOrNull(50) { awaitPointerEvent() } else awaitPointerEvent()
                    val now = SystemClock.uptimeMillis()
                    if (event != null) {
                        val pressed = event.changes.filter { it.pressed }
                        pressed.firstOrNull()?.let { position = it.position }
                        touching = pressed.isNotEmpty()
                        val fingers = pressed.map { Finger(it.position.x / density, it.position.y / density) }
                        recognizer.update(fingers, now).forEach { handler(it, position) }
                        event.changes.forEach { it.consume() }
                    }
                    recognizer.tick(now)?.let { handler(it, position) }
                }
            }
        } finally {
            // Al salir de la pestaña en pleno arrastre se suelta el boton.
            recognizer.cancel().forEach { handler(it, position) }
        }
    }
}
