package net.aallyn.btt.home

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberScrollableState
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import kotlin.math.ceil
import kotlin.math.floor
import net.aallyn.btt.t
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttDialog
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Micro
import net.aallyn.btt.ui.Segments
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Type
import net.aallyn.btt.ui.inkOn
import net.aallyn.btt.ui.well

private enum class Period(val title: String) { Full("home.full"), Now("home.now"), Next("home.next_24h") }

private fun Span.fill(): Color = when {
    color != null -> Color(0xFF000000 or color)
    kind == "corruxion" -> Color(0xFF7A1E8A)
    kind == "fluxion" -> Color(0xFF3A9CBD)
    kind == "mana" -> Color(0xFF3E5A63)
    kind == "stampy" -> Color(0xFF6B513D)
    else -> Ink.Raised
}

@Composable
internal fun CalendarSheet(model: HomeModel) {
    LaunchedEffect(Unit) { model.loadTimeline() }
    var period by rememberSaveable { mutableStateOf(Period.Full) }
    var target by remember { mutableStateOf<Float?>(null) }
    var picked by remember { mutableStateOf<Span?>(null) }
    val timeline = model.timeline
    BttDialog(t("home.yearly_rotation_calendar"), Glyph.Calendar, { model.sheet = null }, 900.dp) {
        Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(Space.S2)) {
            Segments(listOf("local" to t("home.local_time"), "trove" to t("home.trove_time")), if (model.troveTime) "trove" else "local", { picked = null; model.useTroveTime(it == "trove") })
            Segments(Period.entries.map { it.name to t(it.title) }, period.name, { period = Period.valueOf(it) })
            when {
                timeline == null -> if (model.timelineFailed) Note(Glyph.Warning, t("home.error_loading_calendar_data"), bad = true) else Note(Glyph.Clock, t("file_manager.loading"))
                period == Period.Full -> {
                    Pills {
                        BttButton(t("home.today"), { target = timeline.position(model.now) }, glyph = Glyph.Calendar)
                        listOf("corruxion" to "Corruxion", "fluxion" to "Fluxion", "mana" to t("home.mana"), "stampy" to "Stampy").forEach { (kind, name) ->
                            Pill(name, false, {
                                timeline.nearest(kind, model.now)?.let {
                                    picked = it
                                    target = (it.from + it.to) / 2
                                }
                            })
                        }
                    }
                    Chart(timeline, model.now, picked, target, { target = null }) { picked = it }
                    picked?.let { SpanEntry(it, model) }
                }
                else -> {
                    val now = model.now
                    val found = timeline.tracks.map { track -> track to track.spans.filter { if (period == Period.Now) it.start <= now && it.end > now else it.start > now && it.start <= now + DAY } }.filter { it.second.isNotEmpty() }
                    if (found.isEmpty()) Note(Glyph.Calendar, t("home.no_entries_match_this_filter_right_now"))
                    found.forEach { (track, spans) ->
                        Micro(t(track.name))
                        spans.forEach { SpanEntry(it, model) }
                    }
                }
            }
        }
    }
}

@Composable
private fun SpanEntry(span: Span, model: HomeModel) = Slab(edge = span.fill()) {
    val now = model.now
    Column(Modifier.weight(1f), Arrangement.spacedBy(Space.S1)) {
        Text(t(span.name), fontWeight = FontWeight.SemiBold)
        if (span.biomes.isNotEmpty()) Text(span.biomes.joinToString(", ") { t(it) }, style = Type.Label)
        Text(Dates.range(span.start, span.end, Dates.DATE_TIME, model.zone), color = Ink.Muted, style = Type.Label)
        if (span.end > now) Clocked(if (span.start > now) inTime("home.starts_in_time", span.start, now) else inTime("home.ends_in_time", span.end, now))
    }
}

/** Two years of days on one strip. `target` is a day to centre on, given back through `onReached`. */
@Composable
private fun Chart(timeline: Timeline, now: Long, picked: Span?, target: Float?, onReached: () -> Unit, onPick: (Span?) -> Unit) {
    val density = LocalDensity.current
    val measurer = rememberTextMeasurer(160)
    val accent = LocalAccent.current
    val label = Type.Label.copy(color = Ink.Text, fontWeight = FontWeight.SemiBold)
    val small = Type.Label.copy(color = Ink.Muted)
    val line = with(density) { label.fontSize.toPx() * 1.4f }
    val pad = with(density) { 4.dp.toPx() }
    val dayWidth = with(density) { maxOf(48.dp.toPx(), line * 2.6f) }
    val head = line * 3 + pad * 4
    val bar = line + pad * 2
    val row = line + bar + pad * 3
    val total = TIMELINE_DAYS * dayWidth
    var width by remember { mutableFloatStateOf(0f) }
    var offset by rememberSaveable { mutableFloatStateOf(Float.NaN) }
    fun hold(x: Float) = x.coerceIn(0f, (total - width).coerceAtLeast(0f))
    val scroll = rememberScrollableState { delta ->
        val before = offset
        offset = hold(offset - delta)
        before - offset
    }
    LaunchedEffect(target, width, timeline) {
        if (width == 0f) return@LaunchedEffect
        if (target != null) {
            offset = hold(target * dayWidth - width / 2)
            onReached()
        } else if (offset.isNaN()) offset = hold(timeline.position(now) * dayWidth - width / 2)
    }
    fun at(point: Offset): Span? {
        val track = timeline.tracks.getOrNull(floor((point.y - head) / row).toInt()) ?: return null
        val day = (point.x + offset) / dayWidth
        val reach = 12 * density.density / dayWidth
        return track.spans.minByOrNull { maxOf(it.from - day, day - it.to, 0f) }?.takeIf { maxOf(it.from - day, day - it.to) <= reach }
    }
    val monthFormat = Dates.of(Dates.MONTH)
    val weekFormat = Dates.of("EEE")
    val summary = t("home.yearly_rotation_calendar")
    Canvas(
        Modifier.fillMaxWidth().height(with(density) { (head + row * timeline.tracks.size).toDp() }).well().onSizeChanged { width = it.width.toFloat() }
            .scrollable(scroll, Orientation.Horizontal).pointerInput(timeline, dayWidth) { detectTapGestures { onPick(at(it)) } }.semantics { contentDescription = summary },
    ) {
        if (offset.isNaN()) return@Canvas
        val first = floor(offset / dayWidth).toInt().coerceAtLeast(0)
        val last = ceil((offset + size.width) / dayWidth).toInt().coerceAtMost(TIMELINE_DAYS)
        val today = timeline.position(now)
        fun x(day: Float) = day * dayWidth - offset
        fun put(text: String, style: TextStyle, x: Float, y: Float, right: Float, measurer: TextMeasurer) {
            val room = (right - x).toInt()
            if (room > pad * 2) clipRect(x, y, right, y + line * 1.4f) { drawText(measurer.measure(text, style, softWrap = false, maxLines = 1), topLeft = Offset(x, y)) }
        }
        var day = first
        while (day < last) {
            val date = timeline.first.plusDays(day.toLong())
            val end = day + date.lengthOfMonth() - date.dayOfMonth + 1
            put(date.format(monthFormat), label, maxOf(x(day.toFloat()), 0f) + pad * 2, pad, x(end.toFloat()) - pad, measurer)
            day = end
        }
        for (i in first until last) {
            val date = timeline.first.plusDays(i.toLong())
            val left = x(i.toFloat())
            if (i == today.toInt()) drawRect(accent.copy(alpha = 0.12f), Offset(left, line + pad * 2), Size(dayWidth, size.height))
            drawLine(Ink.Hairline, Offset(left, if (date.dayOfMonth == 1) 0f else line + pad * 2), Offset(left, size.height), density.density)
            put(date.format(weekFormat).let { if (it.length > 4) it.take(3) else it }, small, left + pad, line + pad * 2, left + dayWidth, measurer)
            put(date.dayOfMonth.toString(), label, left + pad, line * 2 + pad * 2, left + dayWidth, measurer)
        }
        timeline.tracks.forEachIndexed { i, track ->
            val top = head + row * i
            drawLine(Ink.Hairline, Offset(0f, top), Offset(size.width, top), density.density)
            put(t(track.name), small, pad * 2, top + pad, size.width, measurer)
            val y = top + pad + line
            track.spans.forEach { span ->
                if (span.to < first || span.from > last) return@forEach
                val left = x(span.from)
                val right = x(span.to)
                val fill = span.fill()
                drawRoundRect(fill, Offset(left, y), Size((right - left - density.density).coerceAtLeast(density.density), bar), CornerRadius(pad))
                if (span == picked) drawRoundRect(Ink.Text, Offset(left, y), Size(right - left, bar), CornerRadius(pad), style = androidx.compose.ui.graphics.drawscope.Stroke(density.density * 2))
                val style = label.copy(color = inkOn(fill))
                val name = t(span.name)
                if (right - left > line * 2 && measurer.measure(name, style, softWrap = false, maxLines = 1).size.width <= right - left - pad * 3) put(name, style, maxOf(left, 0f) + pad * 2, y + pad, minOf(right, size.width) - pad, measurer)
            }
        }
        drawRect(accent, Offset(x(today) - density.density, line + pad * 2), Size(density.density * 2, size.height))
    }
}
