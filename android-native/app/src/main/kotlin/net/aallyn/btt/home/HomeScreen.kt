package net.aallyn.btt.home

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import java.time.ZoneId
import net.aallyn.btt.App
import net.aallyn.btt.Screen
import net.aallyn.btt.Strings
import net.aallyn.btt.gems.GemsTab
import net.aallyn.btt.openUrl
import net.aallyn.btt.t
import net.aallyn.btt.ui.Badge
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.ButtonKind
import net.aallyn.btt.ui.Flow
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.GlyphIcon
import net.aallyn.btt.ui.IconButton
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Micro
import net.aallyn.btt.ui.RemotePicture
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Surface
import net.aallyn.btt.ui.Type
import net.aallyn.btt.ui.surface

@Composable
fun HomeScreen(model: HomeModel, onShown: () -> Unit, open: (Screen) -> Unit) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle, Strings.language) { lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { model.watch() } }
    val ready = model.schedules != null
    LaunchedEffect(ready) { if (ready) onShown() }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth >= 720.dp
        val columns = if (wide) 4 else if (maxWidth >= 320.dp) 2 else 1
        Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Alignment.TopCenter) {
            Column(Modifier.widthIn(max = 1200.dp).fillMaxWidth().padding(if (wide) Space.Surface else Space.S2).padding(bottom = Space.S4), Arrangement.spacedBy(Space.S3)) {
                if (!model.supportHidden) Support(model) { open(Screen.About) }
                QuickTools(model, columns) { tool ->
                    tool.tab?.let { tab -> App.gems.select(GemsTab.entries.first { it.key == tab }) }
                    open(Screen.entries.first { it.key == tool.screen })
                }
                model.schedules?.let { NowStrip(model, it, columns) }
                Stats(model, wide)
                val shown = model.order.filter(model::shown)
                shown.forEachIndexed { i, section -> key(section) { SectionCard(model, section, i, shown.size, wide) } }
            }
        }
    }
    when (val sheet = model.sheet) {
        null -> {}
        is Sheet.Buffs -> BuffsSheet(model, sheet.daily)
        is Sheet.Upcoming -> if (sheet.kind == Kind.D15) D15Sheet(model) else UpcomingSheet(model, sheet.kind)
        Sheet.Calendar -> CalendarSheet(model)
        Sheet.Giveaways -> GiveawaysSheet(model)
    }
}

@Composable
private fun Support(model: HomeModel, onSupport: () -> Unit) = Surface {
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S3)) {
        Box(Modifier.padding(top = 2.dp)) { GlyphIcon(Glyph.Heart, 20.dp, Ink.Donate) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Text(t("home.support_card_title"), fontWeight = FontWeight.SemiBold)
            Text(t("home.support_card_copy"), color = Ink.Muted, style = Type.Label)
        }
        IconButton(Glyph.Close, t("home.support_card_dismiss"), onClick = model::hideSupport)
    }
    BttButton(t("home.support_card_cta"), onSupport, glyph = Glyph.Heart)
}

private fun Tool.glyph() = GemsTab.entries.find { it.key == tab }?.glyph ?: Screen.entries.first { it.key == screen }.glyph

@Composable
private fun QuickTools(model: HomeModel, columns: Int, onOpen: (Tool) -> Unit) = Surface {
    Flow {
        Text(t("home.quick_tools"), Modifier.semantics { heading() }, style = Type.Heading)
        Badge(t(if (model.customTools) "home.custom" else "home.most_visited"), if (model.customTools) LocalAccent.current else Ink.Muted)
    }
    val slots = model.tools
    Cells(slots.indices.toList(), columns) { i, modifier -> ToolSlot(slots[i], model.editingTools, model.slot == i, modifier) { tool -> if (model.editingTools) model.openSlot(i) else if (tool != null) onOpen(tool) } }
    model.slot?.let { i ->
        Column(Modifier.fillMaxWidth().clip(controlShape).background(Ink.Page).border(1.dp, Ink.Hairline, controlShape).padding(start = Space.S3, bottom = Space.S2)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(t("home.pick_a_tool"), Modifier.weight(1f), fontWeight = FontWeight.SemiBold)
                IconButton(Glyph.Close, t("common.close")) { model.openSlot(null) }
            }
            Pills(Modifier.padding(end = Space.S3)) {
                Tools.forEach { tool -> Pill(t(tool.label), slots[i] == tool, { model.setTool(i, tool.id) }) }
                Pill(t("home.clear_slot"), false, { model.setTool(i, null) })
            }
        }
    }
    Flow {
        if (model.editingTools) BttButton(t("home.done"), model::doneTools, glyph = Glyph.Check, kind = ButtonKind.Primary)
        else BttButton(t("home.customize"), model::editTools, glyph = Glyph.Pen)
        if (model.customTools) BttButton(t("home.use_auto"), model::autoTools, glyph = Glyph.RotateLeft)
    }
}

@Composable
private fun ToolSlot(tool: Tool?, editing: Boolean, selected: Boolean, modifier: Modifier, onClick: (Tool?) -> Unit) = Row(
    modifier.clip(controlShape).background(if (tool == null) Color.Transparent else Ink.Raised).border(1.dp, if (selected) LocalAccent.current else Ink.Hairline, controlShape)
        .clickable(tool != null || editing, role = Role.Button) { onClick(tool) }.heightIn(min = 48.dp).padding(horizontal = Space.S3, vertical = Space.S2),
    Arrangement.spacedBy(Space.S2),
    Alignment.CenterVertically,
) {
    GlyphIcon(tool?.glyph() ?: Glyph.Plus, 20.dp, if (tool == null) Ink.Muted else Ink.Text)
    Text(t(tool?.label ?: "home.add_tool"), Modifier.weight(1f), color = if (tool == null) Ink.Muted else Ink.Text)
    if (editing && tool != null) GlyphIcon(Glyph.Pen, 14.dp, Ink.Muted)
}

private class NowCell(val color: Color, val label: String, val title: String, val detail: Timed, val urgent: Boolean = false, val onClick: (() -> Unit)?, val mark: @Composable () -> Unit)

@Composable
private fun NowStrip(model: HomeModel, schedules: Schedules, columns: Int) {
    val context = LocalContext.current
    val now = model.now
    fun buff(b: Buff, daily: Boolean, label: String, detail: Timed) = NowCell(hue(b.color), t(label), t(b.name), detail, onClick = { model.sheet = Sheet.Buffs(daily) }) { BuffMark(b) }
    val cells = listOfNotNull(
        schedules.server?.let { buff(it.daily, true, "home.daily_buff", timed("home.resets_in_time", countdown(nextReset(now), now))) },
        schedules.server?.let { buff(it.weekly, false, "home.weekly_buff", timed("home.changes_in_time", countdown(nextWeek(now), now))) },
        model.chaos?.let { chaos ->
            val item = chaos.known(now)
            val page = item?.page.orEmpty()
            NowCell(ChaosColor, t("home.chaos_chest"), t(item?.name ?: "home.chaos_chest"), chaosTime(chaos, now), onClick = if (page.isEmpty()) null else ({ context.openUrl("https://trovesaurus.com/$page") })) { ChaosPicture(item, Modifier.size(24.dp)) }
        },
        departing(cards(schedules, now), now)?.let { card ->
            NowCell(Color(card.color), t("home.departing_soon"), card.name, timed("home.leaves_in_time", countdown(card.end!!, now)), card.urgent, { model.sheet = Sheet.Upcoming(card.kind) }) { GlyphIcon(card.kind.glyph(), 18.dp, Color(card.color)) }
        },
    )
    Cells(cells, columns) { cell, modifier ->
        Slab(modifier, if (cell.urgent) Ink.Danger else Ink.Hairline, Ink.Panel, cell.onClick) {
            Tile(cell.color, cell.mark)
            Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                Micro(cell.label)
                Text(cell.title, fontWeight = FontWeight.SemiBold)
                TimedText(cell.detail)
            }
        }
    }
}

@Composable
internal fun BuffMark(buff: Buff) {
    if (buff.icon.isEmpty()) Text(buff.emoji) else RemotePicture(buff.icon, Modifier.size(24.dp)) { Text(buff.emoji) }
}

internal val ChaosColor = Color(0xFFFFB74D)

internal fun chaosTime(chaos: Chaos, now: Long): Timed = chaos.known(now)?.let { timed("home.changes_in_time", countdown(it.end, now)) }
    ?: ZoneId.systemDefault().let { zone -> Timed(t("home.dates_start_end", "start" to Dates.format(chaos.start, Dates.DATE, zone), "end" to Dates.format(chaos.end, Dates.DATE, zone)), "") }

@Composable
internal fun ChaosPicture(item: ChaosItem?, modifier: Modifier) = RemotePicture(item?.picture ?: CHAOS_BOX, modifier) { RemotePicture(CHAOS_BOX, modifier) { GlyphIcon(Glyph.Box, 18.dp, ChaosColor) } }

@Composable
private fun Stats(model: HomeModel, wide: Boolean) {
    val tiles = listOfNotNull<@Composable (Modifier) -> Unit>(
        if (model.showActivity) ({ ActivityTile(model, it) }) else null,
        if (listOf(model.openGiveaways, model.upcomingGiveaways, model.endedGiveaways).any { !it.failed || it.items.isNotEmpty() }) ({ GiveawayTile(model, it) }) else null,
    )
    if (tiles.isNotEmpty()) Cells(tiles, if (wide) tiles.size else 1) { tile, modifier -> tile(modifier) }
}

@Composable
private fun ActivityTile(model: HomeModel, modifier: Modifier) = Row(modifier.surface().padding(Space.S3), Arrangement.spacedBy(Space.S3), Alignment.CenterVertically) {
    val activity = model.activity.items.firstOrNull()
    Tile(Ink.Success) { GlyphIcon(Glyph.Users, 18.dp, Ink.Success) }
    Column(Modifier.weight(1f), Arrangement.spacedBy(Space.S1)) {
        Flow {
            Micro(t("home.activity.title"))
            activity?.measured?.let { Text(t("home.activity.updated_label", "ago" to Dates.ago(it, model.now)), color = Ink.Muted, style = Type.Label) }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(Space.S3)) {
            listOf(activity?.hour to "home.activity.last_1h", activity?.day to "home.activity.last_24h", activity?.week to "home.activity.last_7d").forEach { (value, name) ->
                Column(Modifier.weight(1f)) {
                    Text(value?.let(Dates::number) ?: "-", style = Type.Heading, fontWeight = FontWeight.Bold)
                    Text(t(name), color = Ink.Muted, style = Type.Label)
                }
            }
        }
        if (!activity?.method.isNullOrEmpty()) Text(activity.method, color = Ink.Muted, style = Type.Label)
    }
}

@Composable
private fun GiveawayTile(model: HomeModel, modifier: Modifier) {
    val now = model.now
    val open = model.openGiveaways.items
    val upcoming = model.upcomingGiveaways.items
    val ended = model.endedGiveaways.items
    val urgent = open.firstOrNull()?.urgent(now) == true
    fun counted(token: String, n: Int) = if (n == 1) t(token) else t("${token}_count", "count" to n.toString())
    val (status, headline, detail) = when {
        open.isNotEmpty() -> Triple(counted("home.giveaways.tile_status_open", open.size), open[0].prize, if (open[0].ends > 0) inTime("home.ends_in_time", open[0].ends, now) else "")
        upcoming.isNotEmpty() -> Triple(counted("home.giveaways.tile_status_upcoming", upcoming.size), upcoming[0].prize, if (upcoming[0].starts > 0) inTime("home.giveaways.starts_in_time", upcoming[0].starts, now) else "")
        ended.isNotEmpty() -> Triple(counted("home.giveaways.tile_status_recent", ended.size), t("home.giveaways.recently_ended_short"), "")
        model.openGiveaways.loading -> Triple("", t("home.giveaways.loading"), "")
        else -> Triple(t("home.giveaways.tile_status_none"), t("home.giveaways.empty_short"), "")
    }
    Slab(modifier, if (urgent) Ink.Danger else Ink.Hairline, Ink.Panel, { model.sheet = Sheet.Giveaways }) {
        Tile(Ink.Warning) { GlyphIcon(Glyph.Gift, 18.dp, Ink.Warning) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Flow {
                Micro(t("home.giveaways.title"))
                if (status.isNotEmpty()) Text(status, color = Ink.Muted, style = Type.Label)
            }
            Text(headline, fontWeight = FontWeight.SemiBold)
            if (detail.isNotEmpty()) Text(detail, color = if (urgent) Ink.DangerText else Ink.Muted, style = Type.Label)
        }
        GlyphIcon(Glyph.ChevronRight, 18.dp, Ink.Muted)
    }
}
