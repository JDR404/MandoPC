package dev.mandopc.net

import java.net.InetAddress
import java.net.Socket
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.concurrent.TimeUnit
import javax.net.SocketFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.X509TrustManager
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.ByteString
import org.json.JSONObject

/** Un PC con el que ya se vinculo este movil. */
data class Credentials(val id: String, val token: String, val fingerprint: String)

sealed interface Login {
    data class Pair(val code: String, val device: String) : Login
    data class Saved(val credentials: Credentials) : Login
}

enum class Failure(val message: String) {
    BAD_CODE("Código incorrecto o caducado"),
    REVOKED("El PC ya no reconoce este móvil. Vincúlalo de nuevo"),
    OTHER_CERTIFICATE("En esa dirección hay otro equipo, no tu PC vinculado. Si reinstalaste MandoPC, vincúlalo de nuevo"),
    NETWORK("No se pudo conectar. Revisa la red y que MandoPC esté abierto en el PC"),
}

data class Ready(val name: String, val monitors: Int, val credentials: Credentials)

/** Los avisos llegan en un hilo de red. */
interface ConnectionListener {
    fun onReady(ready: Ready)
    fun onFrame(data: ByteArray)
    fun onCursor(x: Float, y: Float, visible: Boolean)
    fun onNotice(message: String)

    /** Cambio el numero de monitores del PC con la conexion abierta. */
    fun onMonitors(count: Int) {}

    /** Se llama una sola vez, salvo que se haya cerrado con [Connection.close]. */
    fun onEnd(failure: Failure, wasReady: Boolean)
}

/**
 * Sockets sin el algoritmo de Nagle. Java lo trae activo y, junto con la confirmacion
 * retrasada de Windows, retiene los mensajes pequeños: el puntero se mueve a tirones.
 */
object ImmediateSockets : SocketFactory() {
    private val base = getDefault()
    private fun Socket.immediate() = apply { tcpNoDelay = true }

    override fun createSocket(): Socket = base.createSocket().immediate()
    override fun createSocket(host: String, port: Int): Socket = base.createSocket(host, port).immediate()
    override fun createSocket(host: InetAddress, port: Int): Socket = base.createSocket(host, port).immediate()
    override fun createSocket(host: String, port: Int, localHost: InetAddress, localPort: Int): Socket =
        base.createSocket(host, port, localHost, localPort).immediate()
    override fun createSocket(address: InetAddress, port: Int, localAddress: InetAddress, localPort: Int): Socket =
        base.createSocket(address, port, localAddress, localPort).immediate()
}

/**
 * Conexion cifrada con el PC. Solo se acepta el certificado fijado al vincular; durante la
 * vinculacion se anota el que llega y lo valida despues la prueba del codigo.
 */
class Connection(address: String, private val login: Login, private val listener: ConnectionListener) {
    private val expected = (login as? Login.Saved)?.credentials?.fingerprint

    @Volatile private var seen: ByteArray? = null
    @Volatile private var mismatch = false
    @Volatile private var closed = false
    @Volatile private var ready = false
    private var serverNonce = ""
    private var clientNonce = ""
    private var key = ByteArray(0)
    private var credentials = (login as? Login.Saved)?.credentials

    private val client: OkHttpClient
    private var socket: WebSocket? = null

    private val target = address.trim().let { if (it.contains(':')) it else "$it:${Protocol.PORT}" }

    init {
        val trust = object : X509TrustManager {
            override fun checkClientTrusted(chain: Array<X509Certificate>, authType: String) =
                throw CertificateException("no se admiten clientes")

            override fun checkServerTrusted(chain: Array<X509Certificate>, authType: String) {
                val certificate = chain.firstOrNull() ?: throw CertificateException("sin certificado")
                val fingerprint = Crypto.sha256(certificate.encoded)
                if (expected != null && Crypto.hex(fingerprint) != expected) {
                    mismatch = true
                    throw CertificateException("huella distinta")
                }
                seen = fingerprint
            }

            override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
        }
        val tls = SSLContext.getInstance("TLS").apply { init(null, arrayOf(trust), null) }
        client = OkHttpClient.Builder()
            .socketFactory(ImmediateSockets)
            .sslSocketFactory(tls.socketFactory, trust)
            // La identidad la garantiza la huella fijada, no el nombre.
            .hostnameVerifier { _, _ -> true }
            .connectTimeout(8, TimeUnit.SECONDS)
            .readTimeout(0, TimeUnit.SECONDS)
            .pingInterval(5, TimeUnit.SECONDS)
            .retryOnConnectionFailure(false)
            .build()
    }

    fun open() {
        val request = try {
            Request.Builder().url("https://$target/ws").build()
        } catch (_: IllegalArgumentException) {
            end(Failure.NETWORK)
            return
        }
        socket = client.newWebSocket(request, Events())
    }

    /** Si la conexion aun no esta lista, la orden se descarta. */
    fun send(message: String) {
        if (ready && !closed) socket?.send(message)
    }

    fun close() {
        closed = true
        socket?.let { if (!it.close(1000, null)) it.cancel() }
        release()
    }

    private fun release() {
        client.dispatcher.executorService.shutdown()
        client.connectionPool.evictAll()
    }

    @Synchronized
    private fun end(failure: Failure) {
        if (closed) return
        closed = true
        socket?.cancel()
        release()
        listener.onEnd(failure, ready)
    }

    private inner class Events : WebSocketListener() {
        override fun onMessage(webSocket: WebSocket, text: String) {
            if (closed) return
            try {
                handle(webSocket, JSONObject(text))
            } catch (_: Exception) {
                end(Failure.NETWORK)
            }
        }

        override fun onMessage(webSocket: WebSocket, bytes: ByteString) {
            if (!closed && ready) listener.onFrame(bytes.toByteArray())
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) = end(Failure.NETWORK)

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) =
            end(if (mismatch) Failure.OTHER_CERTIFICATE else Failure.NETWORK)
    }

    private fun handle(webSocket: WebSocket, message: JSONObject) {
        when (message.getString("t")) {
            "hello" -> {
                serverNonce = message.getString("nonce")
                when (login) {
                    is Login.Saved -> webSocket.send(Protocol.auth(login.credentials.id, login.credentials.token))
                    is Login.Pair -> {
                        val fingerprint = checkNotNull(seen)
                        key = Crypto.pairingKey(Crypto.normalizeCode(login.code), fingerprint)
                        clientNonce = Crypto.nonce()
                        val proof = Crypto.proof(key, "client", serverNonce, clientNonce)
                        webSocket.send(Protocol.pair(login.device, clientNonce, proof))
                    }
                }
            }
            "paired" -> {
                val expectedProof = Crypto.proof(key, "server", serverNonce, clientNonce)
                // Quien no conozca el codigo (un intermediario) no puede dar esta prueba.
                if (login !is Login.Pair || !Crypto.same(expectedProof, message.getString("proof"))) {
                    end(Failure.BAD_CODE)
                    return
                }
                credentials = Credentials(
                    message.getString("id"), message.getString("token"), Crypto.hex(checkNotNull(seen)))
            }
            "ready" -> {
                val known = credentials
                // Al vincular es obligatorio haber verificado antes la prueba del PC.
                if (known == null) {
                    end(Failure.BAD_CODE)
                    return
                }
                ready = true
                listener.onReady(Ready(message.getString("name"), message.getJSONArray("monitors").length(), known))
            }
            "error" -> end(if (message.optString("code") == "auth") Failure.REVOKED else Failure.BAD_CODE)
            "cursor" -> listener.onCursor(
                message.getDouble("x").toFloat(), message.getDouble("y").toFloat(), message.getBoolean("visible"))
            "notice" -> listener.onNotice(message.getString("msg"))
            "monitors" -> listener.onMonitors(message.getJSONArray("monitors").length())
        }
    }
}
