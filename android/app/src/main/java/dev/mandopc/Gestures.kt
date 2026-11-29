package dev.mandopc

import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

sealed interface Gesture {
    data object Tap : Gesture
    data object TwoFingerTap : Gesture
    data object LongPress : Gesture

    /** [afterTap]: toque y arrastre, para arrastrar con el boton pulsado. */
    data class DragStart(val afterTap: Boolean) : Gesture
    data class Drag(val dx: Float, val dy: Float) : Gesture
    data object DragEnd : Gesture

    /** Dos dedos: desplazamiento del punto medio, factor de zoom y punto medio actual. */
    data class TwoFingers(val dx: Float, val dy: Float, val zoom: Float, val x: Float, val y: Float) : Gesture
}

data class Finger(val x: Float, val y: Float)

/**
 * Interpreta los toques. Recibe todos los dedos apoyados (en dp) en cada cambio, sin nada
 * propio de Android para poder probarlo.
 */
class GestureRecognizer {
    private var since = 0L
    private var start = Finger(0f, 0f)
    private var last = Finger(0f, 0f)
    private var spread = 0f
    private var most = 0
    private var active = false
    private var dragging = false
    private var held = false
    private var twoMoved = false
    private var afterTap = false
    private var lastTap: Long? = null

    fun update(fingers: List<Finger>, now: Long): List<Gesture> {
        if (fingers.isEmpty()) return finish(now)
        val out = ArrayList<Gesture>()
        if (!active) {
            active = true
            since = now
            start = fingers[0]
            last = fingers[0]
            most = 1
            dragging = false
            held = false
            twoMoved = false
            afterTap = lastTap?.let { now - it < REPEAT } ?: false
        }
        if (fingers.size >= 2) {
            val (a, b) = fingers
            val middle = Finger((a.x + b.x) / 2, (a.y + b.y) / 2)
            val distance = hypot(a.x - b.x, a.y - b.y)
            if (most < 2) {
                most = 2
                // El segundo dedo reemplaza lo que hubiera en curso.
                if (dragging) out.add(Gesture.DragEnd)
                dragging = false
                start = middle
                last = middle
                spread = distance
            } else if (!twoMoved && (hypot(middle.x - start.x, middle.y - start.y) >= SLOP ||
                    kotlin.math.abs(distance - spread) >= SLOP)
            ) {
                twoMoved = true
                last = middle
                spread = distance
            } else if (twoMoved) {
                val zoom = if (spread > 1f) distance / spread else 1f
                out.add(Gesture.TwoFingers(middle.x - last.x, middle.y - last.y, zoom, middle.x, middle.y))
                last = middle
                spread = distance
            }
            return out
        }
        // Tras usar dos dedos, el que queda se ignora hasta levantarlos todos.
        if (most > 1) return out
        val finger = fingers[0]
        if (!dragging) {
            if (hypot(finger.x - start.x, finger.y - start.y) < SLOP) return out
            dragging = true
            out.add(Gesture.DragStart(afterTap))
        }
        if (finger != last) out.add(Gesture.Drag(finger.x - last.x, finger.y - last.y))
        last = finger
        return out
    }

    /** Llamar mientras haya un dedo quieto apoyado. */
    fun tick(now: Long): Gesture? {
        if (!active || dragging || held || most > 1 || now - since < LONG) return null
        held = true
        return Gesture.LongPress
    }

    fun cancel(): List<Gesture> {
        val out = if (active && dragging) listOf(Gesture.DragEnd) else emptyList()
        active = false
        lastTap = null
        return out
    }

    private fun finish(now: Long): List<Gesture> {
        if (!active) return emptyList()
        active = false
        val length = now - since
        if (most > 1) {
            lastTap = null
            return if (!twoMoved && length <= TWO_TAP) listOf(Gesture.TwoFingerTap) else emptyList()
        }
        if (dragging) {
            lastTap = null
            return listOf(Gesture.DragEnd)
        }
        if (held || length > TAP) return emptyList()
        lastTap = now
        return listOf(Gesture.Tap)
    }

    companion object {
        const val SLOP = 7f
        const val TAP = 280L
        const val TWO_TAP = 350L
        const val LONG = 500L
        const val REPEAT = 300L
    }
}

/** Aceleracion del puntero: despacio es preciso, rapido recorre toda la pantalla. */
fun accelerate(dx: Float, dy: Float, sensitivity: Float): Pair<Float, Float> {
    val length = hypot(dx, dy)
    val gain = sensitivity * min(1f + max(length - 2f, 0f) * 0.09f, 3.2f)
    return dx * gain to dy * gain
}

/** Compara el texto antes y despues: cuantos borrados y que texto nuevo enviar. */
fun textChange(before: String, after: String): Pair<Int, String> {
    var common = 0
    while (common < before.length && common < after.length && before[common] == after[common]) common++
    // No partir un caracter de dos unidades (emojis).
    if (common > 0 && Character.isHighSurrogate(before[common - 1])) common--
    return before.codePointCount(common, before.length) to after.substring(common)
}
