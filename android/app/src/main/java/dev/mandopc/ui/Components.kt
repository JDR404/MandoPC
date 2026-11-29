package dev.mandopc.ui

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

object Palette {
    val background = Color(0xFF111418)
    val panel = Color(0xFF1B2027)
    val key = Color(0xFF2A323C)
    val strongKey = Color(0xFF46525F)
    val notch = Color(0xFF5D6A77)
    val accent = Color(0xFF3DDC97)
    val text = Color(0xFFEEF1F4)
    val muted = Color(0xFF8D98A5)
    val danger = Color(0xFFFF6B6B)
}

/** Si los botones vibran al pulsarse. */
val LocalVibrate = compositionLocalOf { true }

@Composable
fun rememberHaptic(): () -> Unit {
    val view = LocalView.current
    val enabled = LocalVibrate.current
    return { if (enabled) view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP) }
}

@Composable
fun Key(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = Palette.key,
    ink: Color = Palette.text,
    shape: Shape = RoundedCornerShape(16.dp),
    size: TextUnit = 14.sp,
    selected: Boolean? = null,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val haptic = rememberHaptic()
    val fill = if (selected == true) Palette.accent else color
    Box(
        modifier
            .clip(shape)
            .background(if (pressed) lerp(fill, Color.White, 0.22f) else fill)
            .clickable(interaction, indication = null, role = Role.Button) {
                haptic()
                onClick()
            }
            .semantics { if (selected != null) this.selected = selected },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text,
            Modifier.padding(horizontal = 4.dp),
            color = if (selected == true) Palette.background else ink,
            fontSize = size,
            fontWeight = FontWeight.Bold,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** Selector de una opcion entre varias. */
@Composable
fun Choice(options: List<String>, chosen: Int, onChoose: (Int) -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(Palette.background).padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        options.forEachIndexed { index, label ->
            Key(label, Modifier.weight(1f).height(48.dp), color = Color.Transparent,
                shape = RoundedCornerShape(12.dp), selected = index == chosen) { onChoose(index) }
        }
    }
}

/** Icono de trazo a partir de un camino SVG de 24x24. */
fun lineIcon(path: String, width: Float = 2f): ImageVector =
    ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
        .addPath(
            pathData = PathParser().parsePathString(path).toNodes(),
            stroke = SolidColor(Color.White),
            strokeLineWidth = width,
            strokeLineCap = StrokeCap.Round,
            strokeLineJoin = StrokeJoin.Round,
        )
        .build()
