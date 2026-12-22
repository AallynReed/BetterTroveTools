package net.aallyn.btt.ui

import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.Hyphens
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import net.aallyn.btt.Settings

/** DESIGN.md's tokens, as native/src/ui/theme.rs has them. */
object Ink {
    val Page = Color(0xFF121212)
    val Panel = Color(0xFF1E1E1E)
    val Raised = Color(0xFF2D2D30)
    val Hairline = Color(0xFF333333)
    val Text = Color(0xFFE0E0E0)
    val Muted = Color(0xFFA3ADC2)
    val Placeholder = Color(0xFF7D8798)
    val Success = Color(0xFF4ADE80)
    val Warning = Color(0xFFFBBF24)
    val Danger = Color(0xFFEF4444)
    val DangerText = Color(0xFFF87171)
    val Donate = Color(0xFFFF6F91)
    val Light = Color(0xFF00BCD4)
    val OnAccentDark = Color(0xFF06222F)
}

object Space {
    val S1 = 4.dp
    val S2 = 8.dp
    val S3 = 12.dp
    val S4 = 16.dp
    val S5 = 24.dp
    val Control = 10.dp
    val Surface = 14.dp
}

object Radius {
    val Control = 8.dp
    val Surface = 10.dp
}

val ControlHeight = 34.dp

object Type {
    lateinit var productSans: FontFamily

    private val base by derivedStateOf { TextStyle(fontFamily = if (Settings.font == "product-sans") productSans else null, hyphens = Hyphens.Auto) }
    val Display get() = base.copy(fontSize = 33.6.sp, fontWeight = FontWeight.ExtraBold, lineHeight = 1.1.em, fontFeatureSettings = "tnum")
    val Title get() = base.copy(fontSize = 24.sp, fontWeight = FontWeight.Bold, lineHeight = 1.2.em)
    val Heading get() = base.copy(fontSize = 16.sp, fontWeight = FontWeight.SemiBold, lineHeight = 1.3.em)
    val Body get() = base.copy(fontSize = 14.sp, lineHeight = 1.4.em)
    val Label get() = base.copy(fontSize = 12.sp, lineHeight = 1.4.em)
    val Micro get() = base.copy(fontSize = 10.sp, fontWeight = FontWeight.ExtraBold, letterSpacing = 1.sp, lineHeight = 1.2.em)
}

val LocalAccent = staticCompositionLocalOf { Color(0xFF5EC6FF) }

fun parseHex(s: String): Color? =
    s.trim().removePrefix("#").takeIf { it.length == 6 }?.toIntOrNull(16)?.let { Color(0xFF000000.toInt() or it) }

/** The ink on a solid accent fill: whichever of white and the dark ink contrasts more. */
fun inkOn(accent: Color): Color {
    val lum = accent.luminance()
    val dark = (lum + 0.05f) / (Ink.OnAccentDark.luminance() + 0.05f)
    return if (dark >= 1.05f / (lum + 0.05f)) Ink.OnAccentDark else Color.White
}

@Composable
fun BttTheme(content: @Composable () -> Unit) {
    val accent = parseHex(Settings.accent) ?: parseHex(Settings.DEFAULT_ACCENT)!!
    val density = LocalDensity.current
    val colors = darkColorScheme(
        primary = accent,
        onPrimary = inkOn(accent),
        background = Ink.Page,
        onBackground = Ink.Text,
        surface = Ink.Panel,
        onSurface = Ink.Text,
        onSurfaceVariant = Ink.Muted,
        surfaceContainer = Ink.Panel,
        outline = Ink.Hairline,
        error = Ink.Danger,
    )
    MaterialTheme(colorScheme = colors) {
        CompositionLocalProvider(
            LocalAccent provides accent,
            LocalContentColor provides Ink.Text,
            LocalTextStyle provides Type.Body,
            LocalTextSelectionColors provides TextSelectionColors(accent, accent.copy(alpha = 0.35f)),
            LocalDensity provides Density(density.density * Settings.uiScale, density.fontScale),
            content = content,
        )
    }
}
