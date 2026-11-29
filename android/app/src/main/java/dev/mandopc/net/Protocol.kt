package dev.mandopc.net

import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Mac
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec
import org.json.JSONObject

/** Lo mismo que `core/src/proto.rs` y `crypto.rs` del PC: deben coincidir. */
object Protocol {
    const val PORT = 47820
    const val DISCOVERY_PORT = 47821
    val DISCOVERY_QUERY = "MANDOPC?1".toByteArray()
    const val MAX_TEXT = 4000

    const val MOD_CTRL = 1
    const val MOD_ALT = 2
    const val MOD_SHIFT = 4
    const val MOD_WIN = 8

    private fun message(type: String) = JSONObject().put("t", type)

    fun pair(device: String, nonce: String, proof: String): String =
        message("pair").put("device", device).put("nonce", nonce).put("proof", proof).toString()

    fun auth(id: String, token: String): String = message("auth").put("id", id).put("token", token).toString()

    fun move(dx: Float, dy: Float): String = message("move").put("dx", dx.toDouble()).put("dy", dy.toDouble()).toString()

    fun scroll(dx: Float, dy: Float): String =
        message("scroll").put("dx", dx.toDouble()).put("dy", dy.toDouble()).toString()

    fun point(monitor: Int, x: Float, y: Float): String =
        message("point").put("m", monitor).put("x", x.toDouble()).put("y", y.toDouble()).toString()

    fun button(button: MouseButton, action: Press): String =
        message("button").put("b", button.wire).put("a", action.wire).toString()

    fun text(value: String): String = message("text").put("s", value.take(MAX_TEXT)).toString()

    fun key(name: String, mods: Int = 0): String = message("key").put("k", name).put("mods", mods).toString()

    fun media(key: Media): String = message("media").put("k", key.wire).toString()

    fun power(action: Power): String = message("power").put("a", action.wire).toString()

    fun screen(view: View?): String {
        val value: Any = view?.let {
            JSONObject().put("monitor", it.monitor).put("width", it.width).put("quality", it.quality).put("fps", it.fps)
        } ?: JSONObject.NULL
        return message("screen").put("view", value).toString()
    }

    val ACK: String = message("ack").toString()
}

enum class MouseButton(val wire: String) { LEFT("left"), RIGHT("right"), MIDDLE("middle") }

enum class Press(val wire: String) { DOWN("down"), UP("up"), CLICK("click") }

enum class Media(val wire: String) {
    PLAY_PAUSE("playpause"), NEXT("next"), PREVIOUS("prev"), MUTE("mute"), VOLUME_UP("volup"), VOLUME_DOWN("voldown")
}

enum class Power(val wire: String) {
    LOCK("lock"), SLEEP("sleep"), SHUTDOWN("shutdown"), RESTART("restart"), CANCEL("cancel")
}

data class View(val monitor: Int, val width: Int, val quality: Int, val fps: Int)

/** Vinculacion por codigo. La clave incluye la huella del certificado que ve cada extremo. */
object Crypto {
    private const val ROUNDS = 200_000

    fun sha256(data: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(data)

    fun hex(data: ByteArray): String = data.joinToString("") { "%02x".format(it.toInt() and 0xff) }

    fun nonce(): String = hex(ByteArray(16).also { SecureRandom().nextBytes(it) })

    fun normalizeCode(text: String): String =
        text.filter { it.code < 128 && it.isLetterOrDigit() }.uppercase()

    fun pairingKey(code: String, fingerprint: ByteArray): ByteArray =
        SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256")
            .generateSecret(PBEKeySpec(code.toCharArray(), fingerprint, ROUNDS, 256))
            .encoded

    fun proof(key: ByteArray, role: String, serverNonce: String, clientNonce: String): String {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(key, "HmacSHA256"))
        return hex(mac.doFinal("$role|$serverNonce|$clientNonce".toByteArray()))
    }

    /** Comparacion en tiempo constante. */
    fun same(a: String, b: String): Boolean = MessageDigest.isEqual(a.toByteArray(), b.toByteArray())
}

/** Un rectangulo en JPEG dentro de [data]. */
data class Tile(val x: Int, val y: Int, val width: Int, val height: Int, val offset: Int, val length: Int)

/** Fotograma binario: solo las zonas de la pantalla que cambiaron (`core/src/frame.rs`). */
class Frame(val width: Int, val height: Int, val full: Boolean, val tiles: List<Tile>) {
    companion object {
        /** Devuelve null si los datos estan truncados o un rectangulo se sale de la imagen. */
        fun parse(data: ByteArray): Frame? {
            if (data.size < 8 || data[0].toInt() != 1) return null
            fun short(at: Int) = (data[at].toInt() and 0xff) or ((data[at + 1].toInt() and 0xff) shl 8)
            val width = short(2)
            val height = short(4)
            if (width !in 1..4096 || height !in 1..4096) return null
            val tiles = ArrayList<Tile>()
            var at = 8
            repeat(short(6)) {
                if (data.size - at < 12) return null
                val x = short(at)
                val y = short(at + 2)
                val w = short(at + 4)
                val h = short(at + 6)
                val length = short(at + 8).toLong() or (short(at + 10).toLong() shl 16)
                at += 12
                if (length > data.size - at || x + w > width || y + h > height) return null
                tiles.add(Tile(x, y, w, h, at, length.toInt()))
                at += length.toInt()
            }
            return if (at == data.size) Frame(width, height, data[1].toInt() != 0, tiles) else null
        }
    }
}
