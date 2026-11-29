package dev.mandopc

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build

/**
 * Pide al telefono que no ahorre energia en el Wi-Fi. Con el ahorro activo los paquetes
 * esperan decenas de milisegundos y el puntero avanza a saltos. Android solo lo aplica con
 * la app a la vista y la pantalla encendida.
 */
class LowLatencyWifi(context: Context) {
    private val lock = runCatching {
        val manager = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            WifiManager.WIFI_MODE_FULL_LOW_LATENCY
        } else {
            @Suppress("DEPRECATION")
            WifiManager.WIFI_MODE_FULL_HIGH_PERF
        }
        manager.createWifiLock(mode, "MandoPC").apply { setReferenceCounted(false) }
    }.getOrNull()

    fun set(active: Boolean) {
        val lock = lock ?: return
        // Si el sistema lo niega, la app sigue funcionando, solo que con mas espera.
        runCatching {
            if (active && !lock.isHeld) lock.acquire() else if (!active && lock.isHeld) lock.release()
        }
    }
}
