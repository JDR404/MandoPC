package dev.mandopc.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.mandopc.MandoViewModel

@Composable
fun SettingsTab(model: MandoViewModel, horizontal: Boolean, canLock: () -> Boolean) {
    val gap = Arrangement.spacedBy(10.dp)
    val scroll = Modifier.fillMaxSize().verticalScroll(rememberScrollState())
    if (horizontal) {
        Row(scroll, gap) {
            Column(Modifier.weight(1f), gap) { MouseSection(model) }
            Column(Modifier.weight(1f), gap) { OtherSections(model, canLock) }
        }
    } else {
        Column(scroll, gap) {
            MouseSection(model)
            OtherSections(model, canLock)
        }
    }
}

@Composable
private fun MouseSection(model: MandoViewModel) {
    val settings = model.settings
    Section("Ratón y rueda") {
        Label("Velocidad del puntero")
        Choice(listOf("Lenta", "Normal", "Rápida"), settings.pointerSpeed) {
            model.update(model.settings.copy(pointerSpeed = it))
        }
        Label("Lado de la rueda")
        Choice(listOf("Izquierda", "Derecha"), if (settings.wheelOnLeft) 0 else 1) {
            model.update(model.settings.copy(wheelOnLeft = it == 0))
        }
        Label("Velocidad de la rueda")
        Choice(listOf("Lenta", "Normal", "Rápida"), settings.wheelSpeed) {
            model.update(model.settings.copy(wheelSpeed = it))
        }
        Toggle("Invertir desplazamiento", settings.invertScroll) {
            model.update(model.settings.copy(invertScroll = it))
        }
        Toggle("Tocar el panel hace clic", settings.tapClicks) {
            model.update(model.settings.copy(tapClicks = it))
        }
    }
}

@Composable
private fun OtherSections(model: MandoViewModel, canLock: () -> Boolean) {
    val settings = model.settings
    var sure by remember { mutableStateOf(false) }
    var unsafe by remember { mutableStateOf(false) }
    Section("Pantalla y respuesta") {
        Label("Calidad de imagen")
        Choice(listOf("Fluida", "Normal", "Nítida"), settings.quality) {
            model.update(model.settings.copy(quality = it))
        }
        Toggle("Vibrar al pulsar", settings.vibrate) { model.update(model.settings.copy(vibrate = it)) }
        Toggle("Mantener el móvil encendido", settings.keepAwake) {
            model.update(model.settings.copy(keepAwake = it))
        }
    }
    Section("Conexión") {
        Label("${settings.name} · vinculado en la red local")
        Toggle("Conectar al abrir la app", settings.autoConnect) {
            model.update(model.settings.copy(autoConnect = it))
        }
        Toggle("Pedir huella o PIN al abrir", settings.requireUnlock) {
            unsafe = it && !canLock()
            if (!unsafe) model.update(model.settings.copy(requireUnlock = it))
        }
        if (unsafe) Label("Activa antes un bloqueo de pantalla en los ajustes del teléfono.")
        Key(if (sure) "¿Seguro? Toca otra vez" else "Olvidar este PC", Modifier.fillMaxWidth().height(52.dp),
            color = if (sure) Palette.danger else Palette.key,
            ink = if (sure) Palette.background else Palette.danger) {
            if (sure) model.forget() else sure = true
        }
    }
}

@Composable
private fun Section(title: String, content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(Palette.panel).padding(14.dp),
        Arrangement.spacedBy(10.dp),
    ) {
        Text(title, color = Palette.accent, fontSize = 15.sp, fontWeight = FontWeight.Bold)
        content()
    }
}

@Composable
private fun Label(text: String) = Text(text, color = Palette.muted, fontSize = 14.sp)

@Composable
private fun Toggle(text: String, on: Boolean, change: (Boolean) -> Unit) {
    val haptic = rememberHaptic()
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).toggleable(on, role = Role.Switch) {
            haptic()
            change(it)
        },
        Arrangement.SpaceBetween,
        Alignment.CenterVertically,
    ) {
        Text(text, Modifier.weight(1f), fontWeight = FontWeight.Bold, fontSize = 14.sp)
        Switch(
            on, onCheckedChange = null,
            colors = SwitchDefaults.colors(
                checkedTrackColor = Palette.accent, checkedThumbColor = Palette.background,
                uncheckedTrackColor = Palette.strongKey, uncheckedThumbColor = Palette.text,
                uncheckedBorderColor = Palette.strongKey,
            ),
        )
    }
}
