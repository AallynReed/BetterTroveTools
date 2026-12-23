package net.aallyn.btt.home

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import net.aallyn.btt.t
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.GlyphIcon
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Picture
import net.aallyn.btt.ui.Radius
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Type
import net.aallyn.btt.ui.parseHex

internal val controlShape = RoundedCornerShape(Radius.Control)

internal fun hue(hex: String): Color = parseHex(hex) ?: Ink.Muted

internal fun Kind.glyph() = when (this) {
    Kind.Corruxion -> Glyph.Burst
    Kind.Fluxion -> Glyph.Sliders
    Kind.Stampy -> Glyph.Paw
    Kind.D15 -> Glyph.Globe
    Kind.Gardening -> Glyph.Sun
    Kind.Mana -> Glyph.Star
}

/** A choice or a toggle in a row of them. */
@Composable
internal fun Pill(text: String, on: Boolean, onClick: () -> Unit, count: Int? = null, glyph: Glyph? = null) {
    val accent = LocalAccent.current
    Row(
        Modifier.minimumInteractiveComponentSize().clip(CircleShape).background(if (on) accent.copy(alpha = 0.14f) else Color.Transparent)
            .border(1.dp, if (on) accent.copy(alpha = 0.45f) else Ink.Hairline, CircleShape).selectable(on, role = Role.Button, onClick = onClick)
            .heightIn(min = 34.dp).padding(horizontal = Space.S3, vertical = 6.dp),
        Arrangement.spacedBy(6.dp),
        Alignment.CenterVertically,
    ) {
        val ink = if (on) accent else Ink.Muted
        if (glyph != null) GlyphIcon(glyph, 16.dp, ink)
        Text(text, color = ink, style = Type.Label, fontWeight = FontWeight.SemiBold)
        if (count != null) Text(count.toString(), color = ink, style = Type.Label)
    }
}

/** Pills bring their own room for touch. */
@Composable
internal fun Pills(modifier: Modifier = Modifier, content: @Composable () -> Unit) = FlowRow(modifier, Arrangement.spacedBy(Space.S2), itemVerticalAlignment = Alignment.CenterVertically) { content() }

/** A glyph or picture on a tile of its own colour. */
@Composable
internal fun Tile(color: Color, content: @Composable () -> Unit) =
    Box(Modifier.size(36.dp).clip(controlShape).background(color.copy(alpha = 0.16f)).border(1.dp, color.copy(alpha = 0.4f), controlShape), Alignment.Center) { content() }

@Composable
internal fun Note(glyph: Glyph, text: String, bad: Boolean = false) = Row(Modifier.padding(vertical = Space.S2), Arrangement.spacedBy(Space.S2), Alignment.CenterVertically) {
    GlyphIcon(glyph, 18.dp, if (bad) Ink.DangerText else Ink.Muted)
    Text(text, color = if (bad) Ink.DangerText else Ink.Muted)
}

@Composable
internal fun Clocked(text: String, color: Color = Ink.Muted) = Row(horizontalArrangement = Arrangement.spacedBy(Space.S1), verticalAlignment = Alignment.CenterVertically) {
    GlyphIcon(Glyph.Clock, 13.dp, color)
    Text(text, color = color, style = Type.Label)
}

@Composable
internal fun TimedText(time: Timed, modifier: Modifier = Modifier) = Text(
    buildAnnotatedString {
        append(time.before)
        withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(time.bold) }
        append(time.after)
    },
    modifier,
    color = Ink.Muted,
    style = Type.Label,
)

@Composable
internal fun BiomePill(biome: Biome, name: String = biome.finalName) = Row(
    Modifier.clip(CircleShape).background(Ink.Raised).border(1.dp, Ink.Hairline, CircleShape).padding(horizontal = Space.S2, vertical = 3.dp),
    Arrangement.spacedBy(Space.S1),
    Alignment.CenterVertically,
) {
    Picture("biomes/${biome.icon}.png", 14.dp)
    Text(t(name), style = Type.Label)
}

/** A bordered card inside a section. */
@Composable
internal fun Slab(modifier: Modifier = Modifier, edge: Color = Ink.Hairline, fill: Color = Ink.Page, onClick: (() -> Unit)? = null, content: @Composable RowScope.() -> Unit) = Row(
    modifier.fillMaxWidth().clip(controlShape).background(fill).border(1.dp, edge, controlShape)
        .then(if (onClick == null) Modifier else Modifier.clickable(role = Role.Button, onClick = onClick))
        .heightIn(min = 48.dp).padding(horizontal = Space.S3, vertical = Space.Control),
    Arrangement.spacedBy(Space.S3),
    Alignment.CenterVertically,
    content,
)

/** Equal cells, `columns` to a row, every row as tall as its tallest. */
@Composable
internal fun <T> Cells(items: List<T>, columns: Int, gap: Dp = Space.S2, cell: @Composable (T, Modifier) -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(gap)) {
    items.chunked(columns).forEach { row ->
        Row(Modifier.fillMaxWidth().height(IntrinsicSize.Max), Arrangement.spacedBy(gap)) {
            row.forEach { cell(it, Modifier.weight(1f).fillMaxHeight()) }
            repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
        }
    }
}
