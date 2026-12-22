package net.aallyn.btt.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import net.aallyn.btt.t

private val shape = RoundedCornerShape(Radius.Control)

/** A section heading inside a card. */
@Composable
fun Heading(glyph: Glyph, text: String, trailing: @Composable RowScope.() -> Unit = {}) =
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(Space.S2), Alignment.CenterVertically) {
        GlyphIcon(glyph, 16.dp, Ink.Muted)
        Text(text, Modifier.weight(1f).semantics { heading() }, style = Type.Heading)
        trailing()
    }

/** An inset well inside a card. */
fun Modifier.well(edge: Color = Ink.Hairline): Modifier = clip(shape).background(Ink.Page).border(1.dp, edge, shape)

@Composable
fun Well(modifier: Modifier = Modifier, edge: Color = Ink.Hairline, content: @Composable ColumnScope.() -> Unit) =
    Column(modifier.fillMaxWidth().well(edge).padding(Space.S3), Arrangement.spacedBy(Space.S2), content = content)

/** A row with a hint behind an info button, shown under the row while it is open. */
@Composable
fun Hinted(hint: String?, modifier: Modifier = Modifier, row: @Composable RowScope.() -> Unit) {
    if (hint == null) {
        Row(modifier.fillMaxWidth(), Arrangement.spacedBy(Space.S2), Alignment.CenterVertically, row)
        return
    }
    var open by rememberSaveable { mutableStateOf(false) }
    Column(modifier) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(Space.S2), Alignment.CenterVertically) {
            row()
            Box(Modifier.offset(x = 14.dp)) { IconButton(Glyph.Info, t("native.more_info"), if (open) LocalAccent.current else Ink.Muted) { open = !open } }
        }
        if (open) Text(hint, Modifier.padding(bottom = Space.S1), color = Ink.Muted, style = Type.Label)
    }
}

/** A control under its name. */
@Composable
fun Labelled(name: String, modifier: Modifier = Modifier, hint: String? = null, value: String = "", control: @Composable () -> Unit) =
    Column(modifier) {
        Hinted(hint) {
            Text(name, Modifier.weight(1f), color = Ink.Muted, style = Type.Label)
            if (value.isNotEmpty()) Text(value, style = Type.Label, fontWeight = FontWeight.Bold)
        }
        control()
    }

@Composable
fun CheckRow(name: String, on: Boolean, onChange: (Boolean) -> Unit, modifier: Modifier = Modifier, hint: String? = null) = Hinted(hint, modifier) {
    val accent = LocalAccent.current
    Row(
        Modifier.weight(1f).clip(shape).toggleable(on, role = Role.Checkbox, onValueChange = onChange).heightIn(min = 48.dp),
        Arrangement.spacedBy(Space.S2),
        Alignment.CenterVertically,
    ) {
        val box = RoundedCornerShape(4.dp)
        Box(Modifier.size(20.dp).clip(box).background(if (on) accent else Ink.Page).border(1.dp, if (on) accent else Ink.Placeholder, box), Alignment.Center) {
            if (on) GlyphIcon(Glyph.Check, 14.dp, inkOn(accent)) else Spacer(Modifier.size(14.dp))
        }
        Text(name, Modifier.weight(1f))
    }
}

/** A setting's name and what it does. */
@Composable
fun Described(name: String, description: String, modifier: Modifier = Modifier) = Column(modifier) {
    Text(name, fontWeight = FontWeight.Medium)
    if (description.isNotEmpty()) Text(description, color = Ink.Muted, style = Type.Label)
}

@Composable
fun ToggleRow(name: String, description: String, on: Boolean, onChange: (Boolean) -> Unit, modifier: Modifier = Modifier) = Row(
    modifier.fillMaxWidth().clip(shape).toggleable(on, role = Role.Switch, onValueChange = onChange).heightIn(min = 48.dp),
    Arrangement.spacedBy(Space.S4),
    Alignment.CenterVertically,
) {
    Described(name, description, Modifier.weight(1f))
    SwitchMark(on)
}

/** A figure under its name. */
@Composable
fun Figure(name: String, value: String, modifier: Modifier = Modifier) = Column(modifier.well().padding(horizontal = Space.S3, vertical = Space.S2)) {
    Text(name, color = Ink.Muted, style = Type.Label)
    Text(value, style = Type.Heading, fontWeight = FontWeight.Bold)
}

/** A name on the left and its value on the right. */
@Composable
fun Line(name: String, value: String, color: Color = Ink.Text) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(Space.S3)) {
    Text(name, Modifier.weight(1f), color = Ink.Muted)
    Text(value, color = color, fontWeight = FontWeight.SemiBold)
}

@Composable
fun Flow(modifier: Modifier = Modifier, content: @Composable () -> Unit) =
    FlowRow(modifier, Arrangement.spacedBy(Space.S2), Arrangement.spacedBy(Space.S2), Alignment.CenterVertically) { content() }

@Composable
fun Pager(page: Int, pages: Int, onPage: (Int) -> Unit) = Row(verticalAlignment = Alignment.CenterVertically) {
    IconButton(Glyph.ChevronLeft, t("native.previous_page"), Ink.Text, page > 0) { onPage(page - 1) }
    Text("${t("common.page")} ${page + 1} / $pages", style = Type.Label)
    IconButton(Glyph.ChevronRight, t("native.next_page"), Ink.Text, page + 1 < pages) { onPage(page + 1) }
}

/** Asks before doing something. */
@Composable
fun ConfirmDialog(title: String, message: String, confirm: String, onClose: () -> Unit, kind: ButtonKind = ButtonKind.Danger, onConfirm: () -> Unit) = BttDialog(
    title,
    Glyph.Warning,
    onClose,
    actions = {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(Space.S2, Alignment.End)) {
            BttButton(t("common.cancel"), onClose)
            BttButton(confirm, {
                onClose()
                onConfirm()
            }, kind = kind)
        }
    },
) { Text(message) }

/** One choice out of a few, side by side. */
@Composable
fun Segments(options: List<Pair<String, String>>, current: String, onSelect: (String) -> Unit, modifier: Modifier = Modifier) =
    Row(modifier.well().padding(Space.S1).selectableGroup(), Arrangement.spacedBy(Space.S1)) {
        val accent = LocalAccent.current
        options.forEach { (key, name) ->
            val on = key == current
            Box(
                Modifier.weight(1f).clip(shape).background(if (on) accent.copy(alpha = 0.16f) else Color.Transparent)
                    .selectable(on, role = Role.Tab) { onSelect(key) }.heightIn(min = 44.dp).padding(horizontal = Space.S2),
                Alignment.Center,
            ) { Text(name, color = if (on) accent else Ink.Muted, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center) }
        }
    }
