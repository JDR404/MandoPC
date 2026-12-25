package dev.mandopc

import android.app.KeyguardManager
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import dev.mandopc.ui.MandoApp

class MainActivity : ComponentActivity() {
    private val model: MandoViewModel by viewModels()
    private val guard by lazy { getSystemService(KeyguardManager::class.java) }
    private val confirm = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        if (it.resultCode == RESULT_OK) model.unlock()
    }

    /** Pantalla del propio Android: acepta huella, cara, PIN o patron. */
    private fun askUnlock() {
        @Suppress("DEPRECATION")
        val intent = guard.createConfirmDeviceCredentialIntent("MandoPC", "Confirma que eres tú para controlar el PC")
        // Nulo si el telefono ya no tiene bloqueo: no hay nada que pedir.
        if (intent == null) model.unlock() else confirm.launch(intent)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT), SystemBarStyle.dark(Color.TRANSPARENT))
        setContent { MandoApp(model, canLock = { guard.isDeviceSecure }, askUnlock = ::askUnlock) }
    }

    override fun onStart() {
        super.onStart()
        model.setVisible(true)
    }

    override fun onStop() {
        model.setVisible(false)
        super.onStop()
    }
}
