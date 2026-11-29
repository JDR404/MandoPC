package dev.mandopc.net

import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.NetworkInterface
import java.net.SocketTimeoutException
import org.json.JSONObject

data class Computer(val name: String, val address: String, val fingerprint: String)

object Discovery {
    /** Pregunta por UDP quien tiene MandoPC en la red. Bloquea durante [millis]. */
    fun search(millis: Int = 1500): List<Computer> {
        val found = LinkedHashMap<String, Computer>()
        runCatching {
            DatagramSocket().use { socket ->
                socket.broadcast = true
                for (target in targets()) {
                    // Una puede fallar (sin red); basta con que salga otra.
                    runCatching {
                        val query = Protocol.DISCOVERY_QUERY
                        socket.send(DatagramPacket(query, query.size, target, Protocol.DISCOVERY_PORT))
                    }
                }
                val buffer = ByteArray(1024)
                val end = System.nanoTime() + millis * 1_000_000L
                while (true) {
                    val left = ((end - System.nanoTime()) / 1_000_000).toInt()
                    if (left <= 0) break
                    socket.soTimeout = left
                    val packet = DatagramPacket(buffer, buffer.size)
                    try {
                        socket.receive(packet)
                    } catch (_: SocketTimeoutException) {
                        break
                    }
                    val host = packet.address.hostAddress ?: continue
                    val reply = runCatching { JSONObject(String(packet.data, 0, packet.length)) }.getOrNull() ?: continue
                    if (reply.optString("app") != "mandopc") continue
                    val port = reply.optInt("port", Protocol.PORT)
                    val address = if (port == Protocol.PORT) host else "$host:$port"
                    val fingerprint = reply.optString("fp")
                    found.getOrPut(fingerprint) { Computer(reply.optString("name", host), address, fingerprint) }
                }
            }
        }
        return found.values.toList()
    }

    /** La difusion general y la de cada red propia: algunos routers filtran la primera. */
    private fun targets(): Set<InetAddress> {
        val targets = mutableSetOf(InetAddress.getByName("255.255.255.255"))
        runCatching {
            for (network in NetworkInterface.getNetworkInterfaces()) {
                if (!network.isUp || network.isLoopback) continue
                network.interfaceAddresses.mapNotNullTo(targets) { it.broadcast }
            }
        }
        return targets
    }
}
