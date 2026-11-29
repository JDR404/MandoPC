package dev.mandopc.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.mandopc.MandoViewModel
import dev.mandopc.Stage

@Composable
fun ConnectScreen(model: MandoViewModel) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
        Column(Modifier.widthIn(max = 520.dp).fillMaxWidth().padding(18.dp), Arrangement.spacedBy(12.dp)) {
            Text("MandoPC", fontSize = 30.sp, fontWeight = FontWeight.Bold)
            if (model.message.isNotEmpty()) Text(model.message, color = Palette.accent)
            val wide = Modifier.fillMaxWidth().height(52.dp)
            if (model.stage == Stage.CONNECTING) {
                Key("Cancelar", wide) { model.disconnect() }
                return@Column
            }
            if (model.settings.credentials != null) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Key("Conectar a ${model.settings.name}", Modifier.weight(1f).height(56.dp),
                        color = Palette.accent, ink = Palette.background) { model.connectSaved() }
                    Key("Olvidar", Modifier.width(96.dp).height(56.dp)) { model.forget() }
                }
            }
            Text("1. Elige tu PC", fontWeight = FontWeight.Bold)
            for (computer in model.computers) {
                Key("${computer.name}  ·  ${computer.address}", wide, selected = model.address == computer.address) {
                    model.address = computer.address
                }
            }
            Key(if (model.searching) "Buscando…" else "Buscar otra vez", wide) { model.search() }
            OutlinedTextField(
                model.address, { model.address = it }, Modifier.fillMaxWidth(),
                label = { Text("Dirección IP del PC") }, singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next),
            )
            Text("2. Código que muestra el PC", fontWeight = FontWeight.Bold)
            OutlinedTextField(
                model.code, { model.code = it.take(12) }, Modifier.fillMaxWidth(),
                label = { Text("ABCD EFGH") }, singleLine = true,
                keyboardOptions = KeyboardOptions(
                    capitalization = KeyboardCapitalization.Characters, autoCorrectEnabled = false,
                    keyboardType = KeyboardType.Password, imeAction = ImeAction.Go,
                ),
                keyboardActions = KeyboardActions(onGo = { model.pair() }),
            )
            Key("Vincular y conectar", wide, color = Palette.accent, ink = Palette.background) { model.pair() }
        }
    }
}
