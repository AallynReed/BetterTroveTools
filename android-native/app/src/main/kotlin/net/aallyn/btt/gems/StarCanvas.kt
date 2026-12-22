package net.aallyn.btt.gems

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import kotlin.math.min
import net.aallyn.btt.t
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.LocalAccent

/** The minor and major star colours of each constellation. */
private val HUES = listOf(0xFFFF8F00 to 0xFFD84315, 0xFF00695C to 0xFF558B2F, 0xFF6A1B9A to 0xFF283593).map { Color(it.first) to Color(it.second) }
private val GOLD = Color(0xFFD8AB45)
private const val ANCHOR = 18f
private const val MAX_ZOOM = 6f

/** Where the chart is looked at. `zoom` 1 fits every star, and `center` is a point of the chart. */
class StarView(chart: StarChart) {
    private val bounds: Rect
    var zoom by mutableFloatStateOf(1f)
        private set
    var center by mutableStateOf(Offset.Zero)
        private set

    init {
        val placed = chart.nodes.mapNotNull { it.at }
        bounds = Rect(placed.minOf { it.x }, placed.minOf { it.y }, placed.maxOf { it.x }, placed.maxOf { it.y }).inflate(26f)
        center = bounds.center
    }

    fun scale(size: Size) = min(size.width / bounds.width, size.height / bounds.height) * zoom

    fun toChart(at: Offset, size: Size) = center + (at - Offset(size.width / 2, size.height / 2)) / scale(size)

    fun move(around: Offset, pan: Offset, factor: Float, size: Size) {
        val held = toChart(around, size)
        zoom = (zoom * factor).coerceIn(1f, MAX_ZOOM)
        val next = held - (around + pan - Offset(size.width / 2, size.height / 2)) / scale(size)
        center = Offset(next.x.coerceIn(bounds.left, bounds.right), next.y.coerceIn(bounds.top, bounds.bottom))
    }

    fun zoomBy(factor: Float) {
        zoom = (zoom * factor).coerceIn(1f, MAX_ZOOM)
    }

    fun reset() {
        zoom = 1f
        center = bounds.center
    }
}

@Composable
fun StarCanvas(model: StarModel, chart: StarChart, view: StarView, modifier: Modifier) {
    val accent = LocalAccent.current
    val name = t("gems.star_chart.interactive_star_chart")
    Canvas(
        modifier.clipToBounds().semantics { contentDescription = name }
            .pointerInput(view) { detectTransformGestures { centroid, pan, zoom, _ -> view.move(centroid, pan, zoom, size.toSize()) } }
            .pointerInput(view) {
                // A star is smaller than a fingertip, so the nearest one within reach takes the tap.
                fun near(at: Offset): StarNode? {
                    val point = view.toChart(at, size.toSize())
                    val reach = 24.dp.toPx() / view.scale(size.toSize())
                    val node = chart.nodes.filter { it.at != null }.minBy { it.distance(point) }
                    return node.takeIf { it.distance(point) <= maxOf(reach, it.kind.radius) }
                }
                fun center(at: Offset): Boolean {
                    val point = view.toChart(at, size.toSize())
                    return (point - Offset(chart.origin.x, chart.origin.y)).getDistance() <= maxOf(ANCHOR, 12.dp.toPx() / view.scale(size.toSize()))
                }
                detectTapGestures(
                    onLongPress = { at -> if (!center(at)) near(at)?.let { model.focus = it.index } },
                    onTap = { at -> if (center(at)) model.clear() else near(at)?.let(model::tap) },
                )
            },
    ) {
        val scale = view.scale(size)
        withTransform({
            translate(size.width / 2 - view.center.x * scale, size.height / 2 - view.center.y * scale)
            scale(scale, scale, Offset.Zero)
        }) { drawChart(model, chart, accent) }
    }
}

private fun StarNode.distance(point: Offset) = (point - Offset(at!!.x, at.y)).getDistance()

private fun At.offset() = Offset(x, y)

private fun DrawScope.drawChart(model: StarModel, chart: StarChart, accent: Color) {
    val selection = model.selection
    val tips = model.tips
    val replaced = model.replaced
    val filtering = model.stat.isNotEmpty() || model.searching

    chart.links.forEach { link ->
        val on = link.node != null && link.node in selection
        drawLine(if (on) accent.copy(alpha = 0.55f) else Ink.Muted.copy(alpha = 0.32f), link.from.offset(), link.to.offset(), 2.5f)
    }
    model.curves.forEach { curve ->
        val path = Path().apply {
            moveTo(curve.from.x, curve.from.y)
            quadraticTo(curve.control.x, curve.control.y, curve.to.x, curve.to.y)
        }
        drawPath(path, Ink.Warning.copy(alpha = if (curve.tip) 0.92f else 0.5f), style = Stroke(2.5f, cap = StrokeCap.Round))
    }
    val any = selection.isNotEmpty()
    drawCircle(if (any) accent.copy(alpha = 0.16f) else Ink.Panel, ANCHOR, chart.origin.offset())
    drawCircle(if (any) accent else Ink.Hairline, ANCHOR, chart.origin.offset(), style = Stroke(4f))

    val lively = selection.mapTo(HashSet()) { chart.nodes[it].constellation }
    chart.nodes.forEach { node ->
        val at = node.at?.offset() ?: return@forEach
        val (minor, major) = HUES[node.constellation]
        val tip = node.index in tips
        val radius = node.kind.radius
        if (node.kind == NodeKind.Root) {
            val active = node.constellation in lively
            val diamond = Path().apply {
                moveTo(at.x, at.y - radius)
                lineTo(at.x + radius, at.y)
                lineTo(at.x, at.y + radius)
                lineTo(at.x - radius, at.y)
                close()
            }
            drawPath(diamond, if (active) Ink.Raised else Ink.Page)
            drawPath(diamond, if (active) lerp(major, Color.White, 0.24f) else major, style = Stroke(4f))
        } else {
            val base = if (node.kind == NodeKind.Major) major else minor
            val selected = node.index in selection
            val lit = node.index in model.withStat || node.index in model.found
            val fill = when {
                tip -> lerp(base, GOLD, 0.34f)
                lit -> lerp(base, Color.White, 0.32f)
                selected -> lerp(base, Color.White, 0.22f)
                else -> base
            }
            val opacity = when {
                node.index in replaced -> 0.24f
                selected || tip || lit -> 1f
                filtering -> 0.2f
                else -> 0.62f
            }
            val (edge, width) = when {
                lit && selected -> Ink.Success to if (tip) 2f else 1.25f
                lit -> Ink.Danger to 2f
                tip -> Ink.Warning to 2f
                selected -> Ink.Text to 1.25f
                else -> Ink.Page to 2f
            }
            drawCircle(fill, radius, at, opacity)
            drawCircle(edge, radius, at, opacity, Stroke(width))
        }
        if (node.index == model.focus) drawCircle(Color.White, radius + 6f, at, style = Stroke(2f))
    }
}
