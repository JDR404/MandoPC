package dev.mandopc.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import android.content.res.Configuration
import android.os.Build
import android.view.InputDevice
import dev.mandopc.MandoViewModel
import dev.mandopc.Stage
import dev.mandopc.Tab

@Composable
fun MandoApp(model: MandoViewModel, canLock: () -> Boolean, askUnlock: () -> Unit) {
    val scheme = darkColorScheme(
        primary = Palette.accent, onPrimary = Palette.background, background = Palette.background,
        surface = Palette.panel, onSurface = Palette.text, onBackground = Palette.text,
    )
    MaterialTheme(colorScheme = scheme) {
        CompositionLocalProvider(LocalVibrate provides model.settings.vibrate) {
            val view = LocalView.current
            val awake = model.settings.keepAwake && model.stage == Stage.CONNECTED
            val connected = model.stage == Stage.CONNECTED
            LaunchedEffect(connected) {
                // Android agrupa los toques por fotograma; para el puntero interesan al instante.
                if (connected && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    view.requestUnbufferedDispatch(InputDevice.SOURCE_CLASS_POINTER)
                }
            }
            DisposableEffect(awake) {
                view.keepScreenOn = awake
                onDispose { view.keepScreenOn = false }
            }
            Surface(Modifier.fillMaxSize(), color = Palette.background, contentColor = Palette.text) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    when {
                        model.locked -> LockScreen(askUnlock)
                        model.stage == Stage.CONNECTED -> Console(model, canLock)
                        else -> ConnectScreen(model)
                    }
                }
            }
        }
    }
}

@Composable
private fun LockScreen(askUnlock: () -> Unit) {
    LaunchedEffect(Unit) { askUnlock() }
    Column(
        Modifier.fillMaxSize().padding(24.dp),
        Arrangement.spacedBy(20.dp, Alignment.CenterVertically),
        Alignment.CenterHorizontally,
    ) {
        Text("MandoPC", fontSize = 30.sp, fontWeight = FontWeight.Bold)
        Text("Bloqueado: confirma que eres tú", color = Palette.muted)
        Key("Desbloquear", Modifier.width(220.dp).height(56.dp), color = Palette.accent,
            ink = Palette.background, onClick = askUnlock)
    }
}

private val TABS = listOf(
    Triple(Tab.MOUSE, "Ratón", "M12 3a6 6 0 0 1 6 6v6a6 6 0 0 1 -12 0V9a6 6 0 0 1 6 -6zM12 7v4"),
    Triple(Tab.SCREEN, "Pantalla", "M3 5h18v11H3zM8 20h8M12 16v4"),
    Triple(Tab.KEYS, "Teclas", "M3 6h18v12H3zM7 10h.01M12 10h.01M17 10h.01M8 14h8"),
    Triple(Tab.CONTROL, "Control", "M8 5l11 7-11 7z"),
    Triple(Tab.SETTINGS, "Ajustes", "M4 7h9M17 7h3M15 5v4M4 17h3M11 17h9M9 15v4"),
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Console(model: MandoViewModel, canLock: () -> Boolean) {
    val horizontal = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
    BackHandler(model.tab != Tab.MOUSE) { model.select(Tab.MOUSE) }
    // Con el teclado abierto se oculta la fila del nombre para que quepan todas las teclas.
    val typing = model.tab == Tab.KEYS && WindowInsets.isImeVisible
    Column(
        Modifier.fillMaxSize().padding(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (horizontal && typing) {
            // En horizontal el teclado deja sitio solo para el campo de texto.
        } else if (horizontal) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                PcName(model.settings.name, Modifier.width(150.dp))
                Navigation(model, horizontal = true, Modifier.weight(1f))
                PowerOff(model, 56)
            }
        } else {
            if (!typing) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                PcName(model.settings.name, Modifier.weight(1f))
                PowerOff(model, 48)
            }
            Navigation(model, horizontal = false, Modifier.fillMaxWidth())
        }
        if (model.message.isNotEmpty()) Text(model.message, color = Palette.danger, fontSize = 13.sp)
        Box(Modifier.weight(1f).fillMaxWidth()) {
            when (model.tab) {
                Tab.MOUSE -> MouseTab(model, horizontal)
                Tab.SCREEN -> ScreenTab(model, horizontal)
                Tab.KEYS -> KeysTab(model, horizontal, typing)
                Tab.CONTROL -> ControlTab(model, horizontal)
                Tab.SETTINGS -> SettingsTab(model, horizontal, canLock)
            }
        }
    }
}

@Composable
private fun PcName(name: String, modifier: Modifier) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(10.dp).clip(CircleShape).background(Palette.accent))
        Spacer(Modifier.width(8.dp))
        Text(name, color = Palette.accent, fontSize = 16.sp, fontWeight = FontWeight.Bold,
            maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** Desconecta el movil; no apaga el PC. */
@Composable
private fun PowerOff(model: MandoViewModel, size: Int) {
    Box(
        Modifier
            .size(size.dp)
            .clip(CircleShape)
            .background(Palette.key)
            .clickable(role = Role.Button) { model.disconnect() }
            .semantics { contentDescription = "Desconectar de ${model.settings.name}" },
        contentAlignment = Alignment.Center,
    ) {
        Icon(lineIcon("M12 3v8M6.5 7a8 8 0 1 0 11 0", 2.5f), null, tint = Palette.text)
    }
}

@Composable
private fun Navigation(model: MandoViewModel, horizontal: Boolean, modifier: Modifier) {
    val haptic = rememberHaptic()
    Row(
        modifier.clip(RoundedCornerShape(18.dp)).background(Palette.panel).padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        for ((tab, label, path) in TABS) {
            val on = model.tab == tab
            val ink = if (on) Palette.background else Palette.text
            val cell = Modifier
                .weight(1f)
                .height(56.dp)
                .clip(RoundedCornerShape(14.dp))
                .background(if (on) Palette.accent else Color.Transparent)
                .clickable(role = Role.Tab) {
                    haptic()
                    model.select(tab)
                }
                .semantics { selected = on }
            val content: @Composable () -> Unit = {
                Icon(lineIcon(path), null, Modifier.size(22.dp), tint = ink)
                Text(label, color = ink, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1)
            }
            if (horizontal) {
                Row(cell, Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
                    content()
                }
            } else {
                Column(cell, Arrangement.Center, Alignment.CenterHorizontally) { content() }
            }
        }
    }
}
