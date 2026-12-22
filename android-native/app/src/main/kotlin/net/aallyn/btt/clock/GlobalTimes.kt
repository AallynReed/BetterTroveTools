package net.aallyn.btt.clock

import android.icu.text.RelativeDateTimeFormatter
import android.text.format.DateFormat
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDefaults
import androidx.compose.material3.DatePickerState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.TimePicker
import androidx.compose.material3.TimePickerDefaults
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import net.aallyn.btt.copyText
import net.aallyn.btt.home.Dates
import net.aallyn.btt.t
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttDialog
import net.aallyn.btt.ui.ButtonKind
import net.aallyn.btt.ui.Flow
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.Heading
import net.aallyn.btt.ui.IconButton
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.Labelled
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Micro
import net.aallyn.btt.ui.Select
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Type
import net.aallyn.btt.ui.Well
import net.aallyn.btt.ui.inkOn
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.temporal.ChronoUnit
import kotlin.math.abs

private enum class Picking { Date, Time }

@Composable
fun GlobalTimes(onClose: () -> Unit) {
    val context = LocalContext.current
    val now by ticking()
    BttDialog(t("app.global_times"), Glyph.Globe, onClose) {
        BoxWithConstraints {
            val wide = maxWidth >= 600.dp
            Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(Space.S3)) {
                Well {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Micro(t("app.current_trove_time"))
                            Text(clockText(now, TroveServer.id), style = Type.Display)
                            Text(dayText(now, TroveServer.id), color = Ink.Muted)
                        }
                        IconButton(Glyph.Copy, t("app.copy_current_trove_time")) {
                            context.copyText("${dayText(now, TroveServer.id)} ${clockText(now, TroveServer.id)}", t("app.server_time_copied_to_clipboard"))
                        }
                    }
                }
                if (wide) {
                    Row(horizontalArrangement = Arrangement.spacedBy(Space.S4)) {
                        Converter(now, Modifier.weight(1f))
                        AllZones(now, Modifier.weight(1f))
                    }
                } else {
                    Converter(now)
                    AllZones(now)
                }
            }
        }
    }
}

@Composable
private fun AllZones(now: Long, modifier: Modifier = Modifier) = Column(modifier, Arrangement.spacedBy(Space.S1)) {
    Heading(Glyph.List, t("app.global_times"))
    zones.forEach { zone ->
        val trove = zone == TroveServer
        Well(edge = if (trove) LocalAccent.current.copy(alpha = 0.45f) else Ink.Hairline) {
            Row(horizontalArrangement = Arrangement.spacedBy(Space.S3), verticalAlignment = Alignment.CenterVertically) {
                Text(t(zone.name), Modifier.weight(1f), color = if (trove) LocalAccent.current else Ink.Text)
                Column(horizontalAlignment = Alignment.End) {
                    Text(clockText(now, zone.id), style = Type.Body.copy(fontFeatureSettings = "tnum"), fontWeight = FontWeight.Bold)
                    Text(dayText(now, zone.id), color = Ink.Muted, style = Type.Label)
                }
            }
        }
    }
}

@Composable
private fun Converter(now: Long, modifier: Modifier = Modifier) = Column(modifier, Arrangement.spacedBy(Space.S2)) {
    val context = LocalContext.current
    var typed by rememberSaveable { mutableStateOf(LocalDateTime.now().truncatedTo(ChronoUnit.MINUTES).toString()) }
    var zone by rememberSaveable { mutableIntStateOf(zones.indexOf(LocalZone)) }
    var stamp by rememberSaveable { mutableStateOf(Stamp.ShortBoth) }
    var picking by rememberSaveable { mutableStateOf<Picking?>(null) }
    val wall = LocalDateTime.parse(typed)
    val ts = instant(wall, zones[zone].id)

    Heading(Glyph.Clock, t("app.time_converter"))
    Text(t("app.convert_to_trove_time_or_copy_a_discord_b5264f"), color = Ink.Muted, style = Type.Label)
    Flow {
        val shown = wall.toEpochSecond(ZoneOffset.UTC)
        BttButton(Dates.format(shown, "yMMMd", ZoneOffset.UTC), { picking = Picking.Date }, glyph = Glyph.Calendar)
        BttButton(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(Dates.locale).format(wall), { picking = Picking.Time }, glyph = Glyph.Clock)
    }
    Labelled(t("native.time_zone")) {
        Select(t("native.time_zone"), zones.mapIndexed { i, it -> i.toString() to t(it.name) }, zone.toString(), { zone = it.toInt() }, Modifier.fillMaxWidth())
    }
    Well {
        Micro(t("common.trove_time"))
        Text(Dates.format(ts, "yMMMdjjmm", TroveServer.id), style = Type.Heading)
    }
    Labelled(t("native.discord_style")) {
        Select(t("native.discord_style"), Stamp.entries.map { it.name to "${t(it.title)} (${preview(it, ts, now)})" }, stamp.name, { stamp = Stamp.valueOf(it) }, Modifier.fillMaxWidth())
    }
    Flow {
        BttButton(t("app.copy_discord_timestamp"), { context.copyText(discordText(ts, stamp), t("app.discord_timestamp_copied")) }, glyph = Glyph.Discord, kind = ButtonKind.Primary)
        BttButton(t("app.copy_normal_timestamp"), { context.copyText(utcText(ts), t("app.timestamp_copied")) }, glyph = Glyph.Copy)
    }

    when (picking) {
        Picking.Date -> PickDate(wall.toLocalDate(), { picking = null }) { typed = it.atTime(wall.toLocalTime()).toString() }
        Picking.Time -> PickTime(wall.toLocalTime(), { picking = null }) { typed = wall.toLocalDate().atTime(it).toString() }
        null -> {}
    }
}

private fun preview(stamp: Stamp, ts: Long, now: Long): String {
    if (stamp.skeleton != null) return Dates.format(ts, stamp.skeleton, ZoneId.systemDefault())
    val (n, span) = distance(ts, now)
    val unit = when (span) {
        Span.Minutes -> RelativeDateTimeFormatter.RelativeUnit.MINUTES
        Span.Hours -> RelativeDateTimeFormatter.RelativeUnit.HOURS
        Span.Days -> RelativeDateTimeFormatter.RelativeUnit.DAYS
        Span.Months -> RelativeDateTimeFormatter.RelativeUnit.MONTHS
    }
    val direction = if (n < 0) RelativeDateTimeFormatter.Direction.LAST else RelativeDateTimeFormatter.Direction.NEXT
    return RelativeDateTimeFormatter.getInstance(Dates.locale).format(abs(n).toDouble(), direction, unit)
}

@Composable
private fun PickerDialog(title: String, glyph: Glyph, onClose: () -> Unit, onDone: () -> Unit, content: @Composable () -> Unit) = BttDialog(
    title,
    glyph,
    onClose,
    actions = {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(Space.S2, Alignment.End)) {
            BttButton(t("common.cancel"), onClose)
            BttButton(t("common.done"), {
                onDone()
                onClose()
            }, kind = ButtonKind.Primary)
        }
    },
) { Box(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()), Alignment.TopCenter) { content() } }

/** The picker works in UTC midnights. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PickDate(date: LocalDate, onClose: () -> Unit, onPick: (LocalDate) -> Unit) {
    val state = remember { DatePickerState(Dates.locale, date.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()) }
    val accent = LocalAccent.current
    val colors = DatePickerDefaults.colors(
        containerColor = Ink.Panel,
        weekdayContentColor = Ink.Muted,
        navigationContentColor = Ink.Text,
        yearContentColor = Ink.Text,
        currentYearContentColor = accent,
        selectedYearContentColor = inkOn(accent),
        selectedYearContainerColor = accent,
        dayContentColor = Ink.Text,
        selectedDayContentColor = inkOn(accent),
        selectedDayContainerColor = accent,
        todayContentColor = accent,
        todayDateBorderColor = accent,
        dividerColor = Ink.Hairline,
    )
    PickerDialog(t("native.pick_date"), Glyph.Calendar, onClose, { state.selectedDateMillis?.let { onPick(Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate()) } }) {
        DatePicker(state, title = null, headline = null, showModeToggle = false, colors = colors)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PickTime(time: LocalTime, onClose: () -> Unit, onPick: (LocalTime) -> Unit) {
    val state = rememberTimePickerState(time.hour, time.minute, DateFormat.is24HourFormat(LocalContext.current))
    val accent = LocalAccent.current
    val colors = TimePickerDefaults.colors(
        clockDialColor = Ink.Page,
        clockDialSelectedContentColor = inkOn(accent),
        clockDialUnselectedContentColor = Ink.Text,
        selectorColor = accent,
        containerColor = Ink.Panel,
        periodSelectorBorderColor = Ink.Hairline,
        periodSelectorSelectedContainerColor = accent.copy(alpha = 0.16f),
        periodSelectorUnselectedContainerColor = Ink.Page,
        periodSelectorSelectedContentColor = accent,
        periodSelectorUnselectedContentColor = Ink.Muted,
        timeSelectorSelectedContainerColor = accent.copy(alpha = 0.16f),
        timeSelectorUnselectedContainerColor = Ink.Page,
        timeSelectorSelectedContentColor = accent,
        timeSelectorUnselectedContentColor = Ink.Text,
    )
    PickerDialog(t("native.pick_time"), Glyph.Clock, onClose, { onPick(LocalTime.of(state.hour, state.minute)) }) { TimePicker(state, colors = colors) }
}
