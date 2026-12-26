package dev.mandopc.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.mandopc.MandoViewModel
import dev.mandopc.net.Protocol
import dev.mandopc.textChange

/** Caracter invisible que permite detectar el borrado con el campo vacio. */
private const val GUARD = "​"

private fun empty() = TextFieldValue(GUARD, TextRange(GUARD.length))

@Composable
fun KeysTab(model: MandoViewModel, horizontal: Boolean, compact: Boolean) {
    val height = if (compact) 42.dp else 48.dp
    val gap = if (compact) 6.dp else 10.dp
    var field by remember { mutableStateOf(empty()) }
    val focus = remember { FocusRequester() }
    // En horizontal el teclado taparia los botones: se abre al tocar el campo.
    LaunchedEffect(Unit) { if (!horizontal) focus.requestFocus() }

    fun change(next: TextFieldValue) {
        if (next.text == field.text) {
            field = next
            return
        }
        val (erase, added) = textChange(field.text, next.text)
        val used = model.type(erase, added.replace(GUARD, ""))
        field = if (used || !next.text.startsWith(GUARD)) empty() else next
    }

    Column(
        // Con el teclado abierto en horizontal hay que poder desplazarse.
        Modifier.fillMaxSize().verticalScroll(rememberScrollState(), reverseScrolling = true),
        verticalArrangement = Arrangement.spacedBy(gap, Alignment.Bottom),
    ) {
        OutlinedTextField(
            field, ::change, Modifier.fillMaxWidth().padding(top = 2.dp).focusRequester(focus),
            label = { Text("Escribe aquí: se envía al PC") }, singleLine = true,
            shape = RoundedCornerShape(16.dp),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
            keyboardActions = KeyboardActions(onSend = {
                model.key("enter")
                field = empty()
            }),
        )
        if (horizontal && compact) return@Column
        if (horizontal) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.Bottom) {
                Shortcuts(model, Modifier.weight(1f), height)
                Arrows(model, height)
            }
        } else {
            Shortcuts(model, Modifier.fillMaxWidth(), height)
            Row(Modifier.fillMaxWidth(), Arrangement.Center) { Arrows(model, height) }
        }
    }
}

@Composable
private fun Shortcuts(model: MandoViewModel, modifier: Modifier, height: Dp) {
    val gap = Arrangement.spacedBy(6.dp)
    val shape = RoundedCornerShape(12.dp)
    Column(modifier, gap) {
        Row(horizontalArrangement = gap) {
            val mods = listOf("Ctrl" to Protocol.MOD_CTRL, "Alt" to Protocol.MOD_ALT,
                "Shift" to Protocol.MOD_SHIFT, "Win" to Protocol.MOD_WIN)
            for ((label, bit) in mods) {
                Key(label, Modifier.weight(1f).height(height), shape = shape,
                    selected = model.modifiers and bit != 0) { model.toggleModifier(bit) }
            }
        }
        Row(horizontalArrangement = gap) {
            val cell = Modifier.weight(1f).height(height)
            Key("Borrar", cell, shape = shape) { model.key("backspace") }
            Key("Supr", cell, shape = shape) { model.key("delete") }
            Key("Escritorio", cell, color = Palette.panel, shape = shape, size = 12.sp) {
                model.shortcut("d", Protocol.MOD_WIN)
            }
            Key("Cerrar ventana", cell, color = Palette.panel, shape = shape, size = 12.sp) {
                model.shortcut("f4", Protocol.MOD_ALT)
            }
        }
        Row(horizontalArrangement = gap) {
            val shortcuts = listOf(
                Triple("Copiar", "c", Protocol.MOD_CTRL), Triple("Pegar", "v", Protocol.MOD_CTRL),
                Triple("Deshacer", "z", Protocol.MOD_CTRL), Triple("Alt+Tab", "tab", Protocol.MOD_ALT))
            for ((label, key, mods) in shortcuts) {
                Key(label, Modifier.weight(1f).height(height), color = Palette.panel, shape = shape) {
                    model.shortcut(key, mods)
                }
            }
        }
    }
}

@Composable
private fun Arrows(model: MandoViewModel, height: Dp) {
    val rows = listOf(
        listOf("Esc" to "esc", "▲" to "up", "Tab" to "tab"),
        listOf("◀" to "left", "Enter" to "enter", "▶" to "right"),
        listOf("Inicio" to "home", "▼" to "down", "Fin" to "end"),
    )
    val arrows = setOf("up", "down", "left", "right")
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        for (row in rows) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                for ((label, key) in row) {
                    val color = when (key) {
                        in arrows -> Palette.strongKey
                        "enter" -> Palette.accent
                        else -> Palette.key
                    }
                    Key(label, Modifier.width(68.dp).height(height), color = color,
                        ink = if (key == "enter") Palette.background else Palette.text,
                        shape = RoundedCornerShape(12.dp)) { model.key(key) }
                }
            }
        }
    }
}
