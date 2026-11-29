package dev.mandopc

import dev.mandopc.net.Crypto
import dev.mandopc.net.Frame
import dev.mandopc.net.Protocol
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LogicTest {
    private fun one(x: Float, y: Float) = listOf(Finger(x, y))
    private fun two(y: Float, gap: Float = 60f) = listOf(Finger(0f, y), Finger(gap, y))

    @Test fun tapAndLongPress() {
        val r = GestureRecognizer()
        r.update(one(0f, 0f), 0)
        assertTrue(r.update(one(3f, 3f), 50).isEmpty())
        assertEquals(listOf(Gesture.Tap), r.update(emptyList(), 100))
        r.update(one(0f, 0f), 1000)
        assertNull(r.tick(1200))
        assertEquals(Gesture.LongPress, r.tick(1600))
        assertNull(r.tick(1700))
        assertTrue(r.update(emptyList(), 1800).isEmpty())
    }

    @Test fun dragAfterTap() {
        val r = GestureRecognizer()
        r.update(one(0f, 0f), 0)
        r.update(emptyList(), 90)
        r.update(one(0f, 0f), 180)
        assertEquals(listOf(Gesture.DragStart(true), Gesture.Drag(10f, 0f)), r.update(one(10f, 0f), 200))
        assertEquals(listOf(Gesture.Drag(2f, 1f)), r.update(one(12f, 1f), 220))
        assertEquals(listOf(Gesture.DragEnd), r.update(emptyList(), 600))
    }

    @Test fun twoFingersScrollInParallel() {
        val r = GestureRecognizer()
        r.update(one(0f, 0f), 0)
        r.update(two(0f), 10)
        assertTrue(r.update(two(10f), 20).isEmpty())
        assertEquals(listOf(Gesture.TwoFingers(0f, 5f, 1f, 30f, 15f)), r.update(two(15f), 30))
        // Al levantar un dedo, el otro no mueve el puntero.
        assertTrue(r.update(one(50f, 50f), 40).isEmpty())
        assertTrue(r.update(emptyList(), 50).isEmpty())
    }

    @Test fun twoFingerTap() {
        val r = GestureRecognizer()
        r.update(one(0f, 0f), 0)
        r.update(two(0f), 20)
        r.update(one(0f, 0f), 90)
        assertEquals(listOf(Gesture.TwoFingerTap), r.update(emptyList(), 100))
    }

    @Test fun typingChanges() {
        assertEquals(0 to "hola", textChange("", "hola"))
        assertEquals(1 to "", textChange("hola", "hol"))
        assertEquals(2 to "ue ", textChange("qeu", "que "))
        assertEquals(1 to "", textChange("año 😀", "año "))
        assertEquals(1 to "😁", textChange("a😀", "a😁"))
    }

    @Test fun acceleration() {
        assertEquals(1f to 0f, accelerate(1f, 0f, 1f))
        assertTrue(accelerate(100f, 0f, 1f).first <= 320f)
    }

    @Test fun codesAndMessages() {
        assertEquals("ABCDEFGH", Crypto.normalizeCode(" abcd-efgh ñ"))
        assertEquals("{\"t\":\"screen\",\"view\":null}".length, Protocol.screen(null).length)
    }

    @Test fun frames() {
        // Dos bloques de 2x1 en una imagen de 2x2.
        val data = byteArrayOf(
            1, 1, 2, 0, 2, 0, 2, 0,
            0, 0, 0, 0, 2, 0, 1, 0, 3, 0, 0, 0, 7, 8, 9,
            0, 0, 1, 0, 2, 0, 1, 0, 1, 0, 0, 0, 5,
        )
        val frame = Frame.parse(data)
        assertNotNull(frame)
        assertEquals(2, frame!!.tiles.size)
        assertEquals(1, frame.tiles[1].length)
        for (cut in data.indices) assertNull(Frame.parse(data.copyOf(cut)))
    }
}
