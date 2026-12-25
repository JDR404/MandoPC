package dev.mandopc

import android.app.Application
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.mandopc.net.Computer
import dev.mandopc.net.Connection
import dev.mandopc.net.ConnectionListener
import dev.mandopc.net.Discovery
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
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

enum class Stage { DISCONNECTED, CONNECTING, CONNECTED }

enum class Tab { MOUSE, SCREEN, KEYS, CONTROL, SETTINGS }

enum class DragMode { PAN, DRAG, WHEEL }

private const val RETRIES = 5
/** Fuera de la app mas de esto, se vuelve a pedir la huella. */
private const val RELOCK_MILLIS = 30_000L
private val QUALITIES = listOf(Triple(960, 45, 30), Triple(1280, 62, 30), Triple(1920, 76, 30))

class MandoViewModel(application: Application) : AndroidViewModel(application) {
    private val store = SettingsStore(application.filesDir)
    private val main = Handler(Looper.getMainLooper())
    private val wifi = LowLatencyWifi(application)

    var settings by mutableStateOf(store.load())
        private set
    var stage by mutableStateOf(Stage.DISCONNECTED)
        private set
    var message by mutableStateOf("")
        private set
    var computers by mutableStateOf(emptyList<Computer>())
        private set
    var searching by mutableStateOf(false)
        private set
    var address by mutableStateOf(settings.address)
    var code by mutableStateOf("")

    var tab by mutableStateOf(Tab.MOUSE)
        private set
    var monitors by mutableIntStateOf(1)
        private set
    var monitor by mutableIntStateOf(0)
        private set
    var modifiers by mutableIntStateOf(0)
        private set

    /** Imagen del PC; [picture] cambia cada vez que se actualiza. */
    var screen: Bitmap? = null
        private set
    var picture by mutableIntStateOf(0)
        private set
    var cursor by mutableStateOf<Offset?>(null)
        private set
    var dragMode by mutableStateOf(DragMode.PAN)
    var zoom by mutableFloatStateOf(1f)
    var pan by mutableStateOf(Offset.Zero)

    /** Apagado o reinicio en marcha: aun se puede cancelar. */
    var pendingPower by mutableStateOf<Power?>(null)
        private set
    private var powerTimer: Job? = null

    private var connection: Connection? = null
    /** Cada conexion tiene un numero: los avisos de una anterior se ignoran. */
    private var generation = 0
    private var attempts = 0
    private var retry: Job? = null
    private var visible = true
    /** El usuario quiere estar conectado (no pulso desconectar). */
    private var wanted = false
    private var hiddenAt = 0L

    /** Falta la huella o el PIN: no se conecta ni se muestra nada del PC. */
    var locked by mutableStateOf(settings.requireUnlock)
        private set

    init {
        if (!locked) begin()
    }

    private fun begin() {
        if (settings.autoConnect && settings.credentials != null) connectSaved() else search()
    }

    fun unlock() {
        if (!locked) return
        locked = false
        if (wanted) connectSaved() else begin()
    }

    private fun lock() {
        locked = true
        drop()
        stage = Stage.DISCONNECTED
        screen = null
        message = ""
    }

    fun update(change: Settings) {
        val quality = settings.quality != change.quality
        settings = change
        store.save(change)
        if (quality) updateStream()
    }

    /**
     * [follow]: se perdio el PC; si aparece en otra direccion se conecta alli, una sola vez para
     * que respuestas falsas en la red no provoquen intentos sin fin.
     */
    fun search(follow: Boolean = false) {
        if (searching) return
        searching = true
        viewModelScope.launch {
            val found = withContext(Dispatchers.IO) { Discovery.search() }
            computers = found
            searching = false
            if (address.isBlank() && found.size == 1) address = found[0].address
            // Si el router cambio la IP del PC guardado se actualiza: la huella lo identifica.
            val fingerprint = settings.credentials?.fingerprint
            val moved = found.firstOrNull { it.fingerprint == fingerprint && it.address != settings.address }
            if (moved != null) {
                update(settings.copy(address = moved.address))
                if (follow && wanted && !locked && stage == Stage.DISCONNECTED) {
                    connectSaved()
                    followed = true
                }
            }
        }
    }

    fun pair() {
        if (address.isBlank() || code.isBlank()) {
            message = "Falta la dirección del PC o el código"
            return
        }
        val device = Build.MODEL ?: "Android"
        start(address.trim(), Login.Pair(code, device))
    }

    fun connectSaved() {
        val credentials = settings.credentials ?: return
        start(settings.address, Login.Saved(credentials))
    }

    fun forget() {
        disconnect()
        update(settings.copy(credentials = null, name = ""))
    }

    fun disconnect() {
        wanted = false
        drop()
        stage = Stage.DISCONNECTED
        message = ""
        search()
    }

    private fun drop() {
        generation++
        retry?.cancel()
        connection?.close()
        connection = null
        wifi.set(false)
    }

    /** Ya se siguio al PC a otra direccion en este intento. */
    private var followed = false

    private fun start(target: String, login: Login) {
        drop()
        followed = false
        wanted = true
        attempts = 0
        message = "Conectando con $target…"
        stage = Stage.CONNECTING
        open(target, login)
    }

    private fun open(target: String, login: Login) {
        val number = ++generation
        connection = Connection(target, login, Listener(number, target)).also { it.open() }
    }

    private inner class Listener(private val number: Int, private val target: String) : ConnectionListener {
        private fun ui(action: () -> Unit) {
            main.post { if (number == generation) action() }
        }

        override fun onReady(ready: Ready) = ui {
            attempts = 0
            update(settings.copy(address = target, name = ready.name, credentials = ready.credentials))
            monitors = ready.monitors.coerceAtLeast(1)
            monitor = monitor.coerceIn(0, monitors - 1)
            code = ""
            message = ""
            screen = null
            stage = Stage.CONNECTED
            wifi.set(visible)
            updateStream()
        }

        // Se descomprime en el hilo de red y se pinta en el de la interfaz.
        override fun onFrame(data: ByteArray) {
            val frame = Frame.parse(data)
            val tiles = frame?.tiles?.map { it to BitmapFactory.decodeByteArray(data, it.offset, it.length) }
            ui {
                if (frame != null && tiles != null) {
                    var target = screen
                    if (target == null || target.width != frame.width || target.height != frame.height) {
                        target = if (frame.full) {
                            Bitmap.createBitmap(frame.width, frame.height, Bitmap.Config.ARGB_8888)
                        } else {
                            null
                        }
                    }
                    if (target != null) {
                        val canvas = Canvas(target)
                        for ((tile, bitmap) in tiles) {
                            if (bitmap != null) canvas.drawBitmap(bitmap, tile.x.toFloat(), tile.y.toFloat(), null)
                        }
                        screen = target
                        picture++
                        message = ""
                    }
                }
                // Se confirma al pintarlo: el PC va al ritmo del movil.
                connection?.send(Protocol.ACK)
            }
        }

        override fun onCursor(x: Float, y: Float, visible: Boolean) = ui {
            cursor = if (visible) Offset(x, y) else null
        }

        override fun onMonitors(count: Int) = ui {
            monitors = count.coerceAtLeast(1)
            if (monitor >= monitors) {
                monitor = 0
                screen = null
                picture++
                resetZoom()
                updateStream()
            }
        }

        override fun onNotice(message: String) = ui { this@MandoViewModel.message = message }

        override fun onEnd(failure: Failure, wasReady: Boolean) = ui {
            connection = null
            wifi.set(false)
            val credentials = settings.credentials
            val canRetry = failure == Failure.NETWORK && credentials != null && wanted &&
                (wasReady || attempts > 0) && attempts < RETRIES
            if (canRetry) {
                attempts++
                stage = Stage.CONNECTING
                message = "Reconectando…"
                retry = viewModelScope.launch {
                    delay(700L * attempts)
                    open(settings.address, Login.Saved(credentials!!))
                }
            } else {
                // Con otro certificado NO se borra la vinculacion: puede ser otro equipo que ahora
                // usa esa direccion, por ejemplo en otra red.
                if (failure == Failure.REVOKED) {
                    update(settings.copy(credentials = null))
                    wanted = false
                }
                stage = Stage.DISCONNECTED
                message = failure.message
                search(follow = !followed && credentials != null)
            }
        }
    }

    /** La aplicacion pasa a segundo plano o vuelve. */
    fun setVisible(now: Boolean) {
        if (visible == now) return
        visible = now
        if (!now) {
            hiddenAt = SystemClock.elapsedRealtime()
        } else if (settings.requireUnlock && !locked &&
            SystemClock.elapsedRealtime() - hiddenAt > RELOCK_MILLIS
        ) {
            lock()
            return
        }
        if (locked) return
        wifi.set(now && stage == Stage.CONNECTED)
        // Si la conexion se perdio con la pantalla apagada, se recupera al volver.
        if (now && wanted && stage == Stage.DISCONNECTED) connectSaved() else updateStream()
    }

    private fun send(text: String) {
        connection?.send(text)
    }

    /** La pantalla solo se transmite mientras se esta mirando. */
    private fun updateStream() {
        val (width, quality, fps) = QUALITIES[settings.quality]
        val view = if (visible && tab == Tab.SCREEN) View(monitor, width, quality, fps) else null
        send(Protocol.screen(view))
    }

    fun select(new: Tab) {
        tab = new
        modifiers = 0
        updateStream()
    }

    fun nextMonitor() {
        monitor = (monitor + 1) % monitors
        screen = null
        picture++
        resetZoom()
        updateStream()
    }

    fun nextQuality() = update(settings.copy(quality = (settings.quality + 1) % 3))

    fun resetZoom() {
        zoom = 1f
        pan = Offset.Zero
    }

    fun move(dx: Float, dy: Float) {
        val (x, y) = accelerate(dx, dy, settings.sensitivity)
        send(Protocol.move(x, y))
    }

    /** Distancia en dp: el contenido sigue al dedo, salvo que se invierta. */
    fun scroll(dx: Float, dy: Float) {
        val factor = settings.wheelFactor * if (settings.invertScroll) -1 else 1
        send(Protocol.scroll(-dx * factor, dy * factor))
    }

    fun click(button: MouseButton) = send(Protocol.button(button, Press.CLICK))

    fun hold(button: MouseButton, down: Boolean) = send(Protocol.button(button, if (down) Press.DOWN else Press.UP))

    fun point(x: Float, y: Float) = send(Protocol.point(monitor, x, y))

    fun toggleModifier(bit: Int) {
        modifiers = modifiers xor bit
    }

    /** Tecla con los modificadores activos, que se sueltan despues. */
    fun key(name: String) {
        send(Protocol.key(name, modifiers))
        modifiers = 0
    }

    fun shortcut(name: String, mods: Int) = send(Protocol.key(name, mods))

    /** Devuelve true si el cambio se uso como atajo y el campo debe vaciarse. */
    fun type(erase: Int, text: String): Boolean {
        // Con Ctrl, Alt o Win activos, una letra es un atajo y no se escribe.
        if (modifiers and Protocol.MOD_SHIFT.inv() != 0 && erase == 0 && text.length == 1) {
            key(text.lowercase())
            return true
        }
        repeat(erase) { send(Protocol.key("backspace")) }
        if (text.isNotEmpty()) send(Protocol.text(text))
        return false
    }

    fun media(key: Media) = send(Protocol.media(key))

    fun power(action: Power) {
        send(Protocol.power(action))
        powerTimer?.cancel()
        pendingPower = if (action == Power.SHUTDOWN || action == Power.RESTART) action else null
        if (pendingPower != null) {
            powerTimer = viewModelScope.launch {
                delay(15_000)
                pendingPower = null
            }
        }
    }

    override fun onCleared() = drop()
}
