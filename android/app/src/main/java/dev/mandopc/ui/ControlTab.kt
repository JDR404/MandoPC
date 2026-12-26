package dev.mandopc.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.mandopc.MandoViewModel
import dev.mandopc.net.Media
import dev.mandopc.net.Power
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val HOLD = 900L

@Composable
fun ControlTab(model: MandoViewModel, horizontal: Boolean) {
    var confirm by remember { mutableStateOf<Power?>(null) }
    if (horizontal) {
        Row(Modifier.fillMaxSize(), Arrangement.SpaceEvenly, Alignment.CenterVertically) {
            Ring(model, Modifier.fillMaxHeight().aspectRatio(1f, matchHeightConstraintsFirst = true))
            Column(Modifier.width(440.dp).verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                Buttons(model, short = true) { confirm = it }
            }
        }
    } else {
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
            Arrangement.spacedBy(14.dp, Alignment.CenterVertically),
            Alignment.CenterHorizontally,
        ) {
            Ring(model, Modifier.widthIn(max = 320.dp).fillMaxWidth().aspectRatio(1f))
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { Buttons(model, short = false) { confirm = it } }
        }
    }
    confirm?.let { action ->
        AlertDialog(
            onDismissRequest = { confirm = null },
            title = {
                Text(when (action) {
                    Power.SLEEP -> "¿Suspender el PC?"
                    Power.RESTART -> "¿Reiniciar el PC en 15 segundos?"
                    else -> "¿Apagar el PC en 15 segundos?"
                })
            },
            confirmButton = {
                TextButton(onClick = {
                    model.power(action)
                    confirm = null
                }) { Text("Sí") }
            },
            dismissButton = { TextButton(onClick = { confirm = null }) { Text("No") } },
        )
    }
}

/** Reproduccion y volumen en forma de mando. */
@Composable
private fun Ring(model: MandoViewModel, modifier: Modifier) {
    Column(modifier.clip(CircleShape).background(Palette.panel).padding(14.dp), Arrangement.spacedBy(4.dp)) {
        val line: @Composable (Modifier, @Composable RowScope.() -> Unit) -> Unit = { lineModifier, content ->
            Row(lineModifier.fillMaxWidth(), Arrangement.spacedBy(4.dp), content = content)
        }
        val shape = RoundedCornerShape(20.dp)
        line(Modifier.weight(1f)) {
            Box(Modifier.weight(1f))
            Key("Vol +", Modifier.weight(1f).fillMaxHeight(), shape = shape) { model.media(Media.VOLUME_UP) }
            Box(Modifier.weight(1f))
        }
        line(Modifier.weight(1f)) {
            Key("Anterior", Modifier.weight(1f).fillMaxHeight(), shape = shape) { model.media(Media.PREVIOUS) }
            Key("Play\nPausa", Modifier.weight(1f).fillMaxHeight(), color = Palette.accent, ink = Palette.background,
                shape = CircleShape, size = 16.sp) { model.media(Media.PLAY_PAUSE) }
            Key("Siguiente", Modifier.weight(1f).fillMaxHeight(), shape = shape) { model.media(Media.NEXT) }
        }
        line(Modifier.weight(1f)) {
            Box(Modifier.weight(1f))
            Key("Vol −", Modifier.weight(1f).fillMaxHeight(), shape = shape) { model.media(Media.VOLUME_DOWN) }
            Box(Modifier.weight(1f))
        }
    }
}

@Composable
private fun Buttons(model: MandoViewModel, short: Boolean, ask: (Power) -> Unit) {
    // En horizontal deben caber todos, sobre todo el de cancelar.
    val height = if (short) 44.dp else 52.dp
    val gap = Arrangement.spacedBy(8.dp)
    val shape = RoundedCornerShape(14.dp)
    Row(Modifier.fillMaxWidth(), gap) {
        val cell = Modifier.weight(1f).height(height)
        // Las flechas avanzan y retroceden en la mayoria de reproductores.
        Key("◀ Atrás", cell, shape = shape) { model.shortcut("left", 0) }
        Key("Silencio", cell, shape = shape) { model.media(Media.MUTE) }
        Key("Adelante ▶", cell, shape = shape) { model.shortcut("right", 0) }
    }
    Key("Pantalla completa", Modifier.fillMaxWidth().height(height), shape = shape) { model.shortcut("f", 0) }
    Row(Modifier.fillMaxWidth(), gap) {
        val cell = Modifier.weight(1f).height(if (short) 46.dp else 56.dp)
        Key("Bloquear", cell, color = Palette.panel, shape = shape) { model.power(Power.LOCK) }
        Key("Suspender", cell, color = Palette.panel, shape = shape) { ask(Power.SLEEP) }
        Key("Reiniciar", cell, color = Palette.panel, ink = Palette.danger, shape = shape) { ask(Power.RESTART) }
    }
    ShutdownButton(model, if (short) 52.dp else 64.dp) { ask(Power.SHUTDOWN) }
    // Siempre disponible: el apagado puede haberse pedido antes de reconectar.
    Key("Cancelar apagado o reinicio", Modifier.fillMaxWidth().height(height), shape = shape) {
        model.power(Power.CANCEL)
    }
}

/**
 * Hay que mantenerlo pulsado y despues confirmar; con el apagado en marcha, un toque lo cancela.
 */
@Composable
private fun ShutdownButton(model: MandoViewModel, height: Dp, ask: () -> Unit) {
    var holding by remember { mutableStateOf(false) }
    val pending by rememberUpdatedState(model.pendingPower)
    val haptic by rememberUpdatedState(rememberHaptic())
    val confirm by rememberUpdatedState(ask)
    val active = holding || model.pendingPower != null
    val text = when {
        model.pendingPower == Power.SHUTDOWN -> "Apagando en 15 s · toca para cancelar"
        model.pendingPower == Power.RESTART -> "Reiniciando en 15 s · toca para cancelar"
        holding -> "Sigue pulsando…"
        else -> "Mantén para apagar"
    }
    Box(
        Modifier
            .fillMaxWidth()
            .height(height)
            .clip(RoundedCornerShape(32.dp))
            .background(if (active) Palette.danger else Palette.key)
            .pointerInput(Unit) {
                detectTapGestures(onPress = {
                    if (pending != null) {
                        if (tryAwaitRelease()) model.power(Power.CANCEL)
                    } else {
                        coroutineScope {
                            holding = true
                            val timer = launch {
                                delay(HOLD)
                                haptic()
                                holding = false
                                confirm()
                            }
                            tryAwaitRelease()
                            timer.cancel()
                            holding = false
                        }
                    }
                })
            }
            .semantics {
                role = Role.Button
                // Con lector de pantalla no se puede mantener: la activacion pide confirmacion.
                onClick(label = text) {
                    if (model.pendingPower == null) confirm() else model.power(Power.CANCEL)
                    true
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Text(text, color = if (active) Palette.background else Palette.danger, fontSize = 16.sp,
            fontWeight = FontWeight.Bold)
    }
}
