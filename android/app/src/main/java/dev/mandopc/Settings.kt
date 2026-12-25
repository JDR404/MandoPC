package dev.mandopc

import dev.mandopc.net.Credentials
import java.io.File
import org.json.JSONObject

data class Settings(
    val address: String = "",
    val name: String = "",
    val credentials: Credentials? = null,
    /** 0 lenta, 1 normal, 2 rapida. */
    val pointerSpeed: Int = 1,
    val wheelOnLeft: Boolean = false,
    val wheelSpeed: Int = 1,
    val invertScroll: Boolean = false,
    val tapClicks: Boolean = true,
    /** 0 fluida, 1 normal, 2 nitida. */
    val quality: Int = 1,
    val vibrate: Boolean = true,
    val keepAwake: Boolean = true,
    val autoConnect: Boolean = true,
    /** Pedir huella, cara o PIN del telefono al abrir. */
    val requireUnlock: Boolean = false,
) {
    val sensitivity get() = floatArrayOf(0.9f, 1.5f, 2.4f)[pointerSpeed.coerceIn(0, 2)]
    val wheelFactor get() = floatArrayOf(2.4f, 4f, 7f)[wheelSpeed.coerceIn(0, 2)]
}

/** Guardado en los archivos privados de la app (sin copias de seguridad). */
class SettingsStore(folder: File) {
    private val file = File(folder, "mandopc.json")

    fun load(): Settings = runCatching {
        val json = JSONObject(file.readText())
        val saved = json.optJSONObject("credentials")?.let {
            Credentials(it.getString("id"), it.getString("token"), it.getString("fingerprint"))
        }
        val base = Settings()
        Settings(
            address = json.optString("address"),
            name = json.optString("name"),
            credentials = saved,
            pointerSpeed = json.optInt("pointerSpeed", base.pointerSpeed),
            wheelOnLeft = json.optBoolean("wheelOnLeft", base.wheelOnLeft),
            wheelSpeed = json.optInt("wheelSpeed", base.wheelSpeed),
            invertScroll = json.optBoolean("invertScroll", base.invertScroll),
            tapClicks = json.optBoolean("tapClicks", base.tapClicks),
            quality = json.optInt("quality", base.quality).coerceIn(0, 2),
            vibrate = json.optBoolean("vibrate", base.vibrate),
            keepAwake = json.optBoolean("keepAwake", base.keepAwake),
            autoConnect = json.optBoolean("autoConnect", base.autoConnect),
            requireUnlock = json.optBoolean("requireUnlock", base.requireUnlock),
        )
    }.getOrDefault(Settings())

    fun save(settings: Settings) {
        val json = JSONObject()
            .put("address", settings.address)
            .put("name", settings.name)
            .put("pointerSpeed", settings.pointerSpeed)
            .put("wheelOnLeft", settings.wheelOnLeft)
            .put("wheelSpeed", settings.wheelSpeed)
            .put("invertScroll", settings.invertScroll)
            .put("tapClicks", settings.tapClicks)
            .put("quality", settings.quality)
            .put("vibrate", settings.vibrate)
            .put("keepAwake", settings.keepAwake)
            .put("autoConnect", settings.autoConnect)
            .put("requireUnlock", settings.requireUnlock)
        settings.credentials?.let {
            json.put("credentials",
                JSONObject().put("id", it.id).put("token", it.token).put("fingerprint", it.fingerprint))
        }
        runCatching {
            val temp = File(file.path + ".tmp")
            temp.writeText(json.toString())
            temp.renameTo(file)
        }
    }
}
