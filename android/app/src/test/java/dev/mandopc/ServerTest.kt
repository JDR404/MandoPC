package dev.mandopc

import dev.mandopc.net.Connection
import dev.mandopc.net.ConnectionListener
import dev.mandopc.net.Credentials
import dev.mandopc.net.Failure
import dev.mandopc.net.Frame
import dev.mandopc.net.Login
import dev.mandopc.net.Media
import dev.mandopc.net.MouseButton
import dev.mandopc.net.Power
import dev.mandopc.net.Press
import dev.mandopc.net.Protocol
import dev.mandopc.net.Ready
import dev.mandopc.net.View
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/**
 * La app contra el servidor Rust de ensayo (no toca el PC):
 * `cargo run -p mandopc --example ensayo -- <carpeta> 47830` y `MANDOPC_CODE=<codigo>`.
 */
class ServerTest {
    private class Events : ConnectionListener {
        val queue = LinkedBlockingQueue<Any>()
        override fun onReady(ready: Ready) { queue.add(ready) }
        override fun onFrame(data: ByteArray) { queue.add(data) }
        override fun onCursor(x: Float, y: Float, visible: Boolean) {}
        override fun onNotice(message: String) {}
        override fun onEnd(failure: Failure, wasReady: Boolean) { queue.add(failure) }
        fun next(): Any = checkNotNull(queue.poll(10, TimeUnit.SECONDS)) { "sin respuesta" }
    }

    private fun connect(login: Login): Pair<Connection, Events> {
        val events = Events()
        val connection = Connection("127.0.0.1:47830", login, events)
        connection.open()
        return connection to events
    }

    @Test fun againstTheRustServer() {
        val code = System.getProperty("mandopc.code").orEmpty()
        assumeTrue("sin MANDOPC_CODE", code.isNotEmpty())

        val (bad, badEvents) = connect(Login.Pair("AAAAAAAA", "prueba"))
        assertEquals(Failure.BAD_CODE, badEvents.next())
        bad.close()

        val (first, firstEvents) = connect(Login.Pair(code.lowercase(), "Prueba Kotlin"))
        val paired = firstEvents.next() as Ready
        assertEquals("ENSAYO", paired.name)
        first.close()

        val saved = paired.credentials
        val (wrong, wrongEvents) = connect(Login.Saved(saved.copy(fingerprint = "0".repeat(64))))
        assertEquals(Failure.OTHER_CERTIFICATE, wrongEvents.next())
        wrong.close()
        val (stranger, strangerEvents) = connect(Login.Saved(Credentials(saved.id, "x", saved.fingerprint)))
        assertEquals(Failure.REVOKED, strangerEvents.next())
        stranger.close()

        val (session, events) = connect(Login.Saved(saved))
        assertTrue(events.next() is Ready)
        listOf(
            Protocol.move(5f, -3f), Protocol.button(MouseButton.LEFT, Press.CLICK), Protocol.scroll(0f, -120f),
            Protocol.point(0, 1f, 1f), Protocol.text("ñandú 😀"), Protocol.key("c", Protocol.MOD_CTRL),
            Protocol.media(Media.PLAY_PAUSE), Protocol.power(Power.LOCK),
            Protocol.screen(View(0, 960, 60, 30)),
        ).forEach(session::send)
        val full = Frame.parse(events.next() as ByteArray)!!
        assertTrue(full.full)
        assertEquals(960 to 540, full.width to full.height)
        session.send(Protocol.ACK)
        // Mas que varios latidos: la conexion sigue viva.
        repeat(120) {
            val frame = events.next()
            assertTrue("$frame", frame is ByteArray)
            session.send(Protocol.ACK)
            Thread.sleep(100)
        }
        session.send(Protocol.screen(null))
        session.close()
    }
}
