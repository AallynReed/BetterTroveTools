package net.aallyn.btt.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import net.aallyn.btt.t
import java.math.BigDecimal
import java.util.Locale
import kotlin.math.roundToInt

private val controlShape = RoundedCornerShape(Radius.Control)
private val surfaceShape = RoundedCornerShape(Radius.Surface)

@Composable
fun GlyphIcon(glyph: Glyph, size: Dp, color: Color, description: String? = null) =
    Icon(glyph.vector, description, Modifier.size(size), tint = color)

@Composable
fun Micro(text: String, color: Color = Ink.Muted, modifier: Modifier = Modifier) =
    Text(text.uppercase(Locale.ROOT), modifier, color = color, style = Type.Micro)

/** A resting surface: panel graphite on a hairline. */
fun Modifier.surface(edge: Color = Ink.Hairline): Modifier = clip(surfaceShape).background(Ink.Panel).border(1.dp, edge, surfaceShape)

@Composable
fun Surface(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) =
    Column(modifier.fillMaxWidth().surface().padding(Space.Surface), Arrangement.spacedBy(Space.Control), content = content)

enum class ButtonKind { Primary, Secondary, Danger }

@Composable
fun BttButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, glyph: Glyph? = null, kind: ButtonKind = ButtonKind.Secondary, enabled: Boolean = true) {
    val primary = kind == ButtonKind.Primary
    val accent = LocalAccent.current
    val ink = when (kind) {
        ButtonKind.Primary -> inkOn(accent)
        ButtonKind.Secondary -> Ink.Text
        ButtonKind.Danger -> Ink.DangerText
    }
    val fill = when (kind) {
        ButtonKind.Primary -> accent
        ButtonKind.Secondary -> Ink.Raised
        ButtonKind.Danger -> Ink.Danger.copy(alpha = 0.16f)
    }
    val edge = when (kind) {
        ButtonKind.Primary -> Color.Transparent
        ButtonKind.Secondary -> Ink.Hairline
        ButtonKind.Danger -> Ink.Danger.copy(alpha = 0.45f)
    }
    Row(
        modifier
            .minimumInteractiveComponentSize()
            .alpha(if (enabled) 1f else 0.45f)
            .clip(controlShape)
            .background(fill)
            .border(1.dp, edge, controlShape)
            .clickable(enabled, role = Role.Button, onClick = onClick)
            .heightIn(min = ControlHeight)
            .padding(horizontal = if (primary) 20.dp else 12.dp, vertical = 6.dp),
        Arrangement.spacedBy(Space.S2, Alignment.CenterHorizontally),
        Alignment.CenterVertically,
    ) {
        if (glyph != null) GlyphIcon(glyph, 16.dp, ink)
        Text(text, color = ink, fontWeight = if (primary) FontWeight.SemiBold else null)
    }
}

/** An icon alone. The press area is 48dp whatever the drawing's size. */
@Composable
fun IconButton(glyph: Glyph, name: String, color: Color = Ink.Muted, enabled: Boolean = true, onClick: () -> Unit) =
    Box(Modifier.size(48.dp).alpha(if (enabled) 1f else 0.4f).clip(controlShape).clickable(enabled, role = Role.Button, onClick = onClick), Alignment.Center) { GlyphIcon(glyph, 18.dp, color, name) }

/** The one dialog card: a title with a close button, a body, and actions. A body that can be long brings its own scrolling. */
@Composable
fun BttDialog(title: String, glyph: Glyph, onClose: () -> Unit, maxHeight: Dp = 640.dp, actions: @Composable () -> Unit = {}, content: @Composable ColumnScope.() -> Unit) {
    val scaled = LocalDensity.current
    Dialog(onClose, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        CompositionLocalProvider(LocalDensity provides scaled) {
            Column(
                Modifier.safeDrawingPadding().padding(Space.S3).widthIn(max = 720.dp).fillMaxWidth().heightIn(max = maxHeight).surface().padding(start = Space.S4, end = Space.S4, bottom = Space.S4, top = Space.S1),
                Arrangement.spacedBy(Space.S2),
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(Space.S2), verticalAlignment = Alignment.CenterVertically) {
                    GlyphIcon(glyph, 18.dp, LocalAccent.current)
                    Text(title, Modifier.weight(1f).semantics { heading() }, style = Type.Heading)
                    IconButton(Glyph.Close, t("common.close"), onClick = onClose)
                }
                Column(Modifier.weight(1f, fill = false), Arrangement.spacedBy(Space.S2), content = content)
                actions()
            }
        }
    }
}

/** A summary chip: a bold name and its value. */
@Composable
fun Chip(name: String, value: String = "") {
    val shape = CircleShape
    Row(
        Modifier.clip(shape).background(Ink.Raised).border(1.dp, Ink.Hairline, shape).padding(horizontal = 10.dp, vertical = 4.dp),
        Arrangement.spacedBy(Space.S1),
        Alignment.CenterVertically,
    ) {
        Text(name, style = Type.Label, fontWeight = FontWeight.Bold)
        if (value.isNotEmpty()) Text(value, style = Type.Label)
    }
}

@Composable
fun Badge(text: String, color: Color) {
    val shape = CircleShape
    Text(
        text,
        Modifier.clip(shape).background(color.copy(alpha = 0.12f)).border(1.dp, color.copy(alpha = 0.35f), shape).padding(horizontal = 8.dp, vertical = 2.dp),
        color = color,
        style = Type.Label,
        fontWeight = FontWeight.SemiBold,
    )
}

/** The switch drawing alone. The row that holds it takes the press. */
@Composable
fun SwitchMark(on: Boolean) {
    val accent = LocalAccent.current
    val track by animateColorAsState(if (on) accent else Ink.Raised, label = "track")
    val x by animateDpAsState(if (on) 22.dp else 4.dp, label = "knob")
    Box(Modifier.size(42.dp, 24.dp).clip(CircleShape).background(track).border(1.dp, if (on) accent else Ink.Hairline, CircleShape), Alignment.CenterStart) {
        Box(Modifier.offset { androidx.compose.ui.unit.IntOffset(x.roundToPx(), 0) }.size(16.dp).background(if (on) inkOn(accent) else Ink.Muted, CircleShape))
    }
}

/** A range with no handle: the filled share of the track is the reading. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BttSlider(name: String, value: Double, min: Double, max: Double, step: Double, onChange: (Double) -> Unit, modifier: Modifier = Modifier) {
    val accent = LocalAccent.current
    val shown = value.coerceIn(min, max)
    Slider(
        value = shown.toFloat(),
        onValueChange = {
            val stepped = (min + ((it - min) / step).roundToInt() * step).coerceIn(min, max)
            if (stepped != value) onChange(stepped)
        },
        modifier = modifier.semantics { contentDescription = name },
        valueRange = min.toFloat()..max.toFloat(),
        thumb = { Spacer(Modifier.size(0.dp)) },
        track = {
            val share = if (max > min) ((shown - min) / (max - min)).toFloat() else 0f
            Box(Modifier.fillMaxWidth().height(8.dp).clip(CircleShape).background(Ink.Page).border(1.dp, Ink.Hairline, CircleShape)) {
                Box(Modifier.fillMaxWidth(share).fillMaxHeight().background(accent, CircleShape))
            }
        },
    )
}

private fun plain(v: Double): String = BigDecimal(v).setScale(4, java.math.RoundingMode.HALF_EVEN).stripTrailingZeros().toPlainString()

/** A number typed directly, held between `min` and `max` as it is typed. Empty reads as `min`. */
@Composable
fun NumberField(name: String, value: Double, min: Double, max: Double, onChange: (Double) -> Unit, modifier: Modifier = Modifier) {
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    var text by remember { mutableStateOf(plain(value)) }
    LaunchedEffect(value, focused) { if (!focused || (text.toDoubleOrNull() ?: min) != value) text = plain(value) }
    FieldBox(
        text,
        { typed ->
            val kept = typed.replace(',', '.').filter { it.isDigit() || it == '.' || it == '-' }
            val parsed = kept.toDoubleOrNull() ?: min
            val held = parsed.coerceIn(min, max)
            text = if (held == parsed) kept else plain(held)
            if (held != value) onChange(held)
        },
        modifier.semantics { contentDescription = name },
        source = source,
        keyboard = KeyboardType.Decimal,
    )
}

@Composable
fun FieldBox(
    value: String,
    onChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    placeholder: String = "",
    invalid: Boolean = false,
    source: MutableInteractionSource = remember { MutableInteractionSource() },
    keyboard: KeyboardType = KeyboardType.Text,
    lines: Int = 1,
) {
    val accent = LocalAccent.current
    val focus = LocalFocusManager.current
    val focused by source.collectIsFocusedAsState()
    val edge = if (invalid) Ink.Danger else if (focused) accent else Ink.Hairline
    BasicTextField(
        value,
        onChange,
        modifier,
        textStyle = Type.Body.copy(color = Ink.Text),
        singleLine = lines == 1,
        minLines = lines,
        cursorBrush = SolidColor(accent),
        interactionSource = source,
        keyboardOptions = KeyboardOptions(keyboardType = keyboard, imeAction = if (lines == 1) ImeAction.Done else ImeAction.Default),
        keyboardActions = KeyboardActions { focus.clearFocus() },
    ) { inner ->
        Box(
            Modifier.clip(controlShape).background(Ink.Page).border(1.dp, edge, controlShape).heightIn(min = 40.dp).padding(horizontal = 10.dp, vertical = 8.dp),
            if (lines == 1) Alignment.CenterStart else Alignment.TopStart,
        ) {
            if (value.isEmpty()) Text(placeholder, color = Ink.Placeholder, maxLines = lines)
            inner()
        }
    }
}

/** A drop-down of `(key, caption)` options. */
@Composable
fun Select(name: String, options: List<Pair<String, String>>, selected: String, onSelect: (String) -> Unit, modifier: Modifier = Modifier) {
    var open by remember { mutableStateOf(false) }
    val accent = LocalAccent.current
    val scaled = LocalDensity.current
    Box(modifier) {
        Row(
            Modifier
                .fillMaxWidth()
                .minimumInteractiveComponentSize()
                .clip(controlShape)
                .background(Ink.Page)
                .border(1.dp, if (open) accent else Ink.Hairline, controlShape)
                .clickable(role = Role.DropdownList) { open = true }
                .semantics { contentDescription = name }
                .heightIn(min = 40.dp)
                .padding(horizontal = 10.dp, vertical = 8.dp),
            Arrangement.spacedBy(Space.S2),
            Alignment.CenterVertically,
        ) {
            Text(options.firstOrNull { it.first == selected }?.second.orEmpty(), Modifier.weight(1f))
            GlyphIcon(Glyph.ChevronDown, 14.dp, Ink.Muted)
        }
        DropdownMenu(open, { open = false }, Modifier.widthIn(min = 200.dp), shape = controlShape, containerColor = Ink.Panel, border = androidx.compose.foundation.BorderStroke(1.dp, Ink.Hairline)) {
            CompositionLocalProvider(LocalDensity provides scaled) {
                options.forEach { (key, caption) ->
                    DropdownMenuItem(
                        text = { Text(caption, style = Type.Body, color = if (key == selected) accent else Ink.Text) },
                        onClick = {
                            open = false
                            onSelect(key)
                        },
                    )
                }
            }
        }
    }
}

data class TabItem(val key: String, val glyph: Glyph, val caption: String)

/**
 * Tabs inside a view. On a narrow page every tab shares one row with its name under its icon, so
 * no tab hides and a long name can wrap.
 */
@Composable
fun TabRow(tabs: List<TabItem>, current: String, onSelect: (String) -> Unit, stacked: Boolean, modifier: Modifier = Modifier) {
    val accent = LocalAccent.current
    Row(modifier.height(IntrinsicSize.Max).selectableGroup(), Arrangement.spacedBy(if (stacked) Space.S1 else Space.S2)) {
        tabs.forEach { tab ->
            val on = tab.key == current
            val ink = if (on) accent else Ink.Muted
            val box = (if (stacked) Modifier.weight(1f).fillMaxHeight().heightIn(min = 56.dp) else Modifier.minimumInteractiveComponentSize())
                .clip(controlShape)
                .background(if (on) accent.copy(alpha = 0.14f) else Color.Transparent)
                .border(1.dp, if (on) accent.copy(alpha = 0.45f) else Color.Transparent, controlShape)
                .selectable(on, role = Role.Tab) { onSelect(tab.key) }
            val weight = if (on) FontWeight.SemiBold else FontWeight.Normal
            if (stacked) {
                Column(box.padding(horizontal = 2.dp, vertical = 8.dp), Arrangement.spacedBy(Space.S1), Alignment.CenterHorizontally) {
                    GlyphIcon(tab.glyph, 18.dp, ink)
                    Text(tab.caption, color = ink, style = Type.Label, fontWeight = weight, textAlign = TextAlign.Center)
                }
            } else {
                Row(box.heightIn(min = ControlHeight).padding(horizontal = 14.dp), Arrangement.spacedBy(Space.S2), Alignment.CenterVertically) {
                    GlyphIcon(tab.glyph, 16.dp, ink)
                    Text(tab.caption, color = ink, fontWeight = weight)
                }
            }
        }
    }
}
