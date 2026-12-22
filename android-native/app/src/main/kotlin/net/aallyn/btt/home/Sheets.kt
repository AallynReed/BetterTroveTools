package net.aallyn.btt.home

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import java.text.NumberFormat
import net.aallyn.btt.openUrl
import net.aallyn.btt.t
import net.aallyn.btt.ui.Badge
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttDialog
import net.aallyn.btt.ui.ButtonKind
import net.aallyn.btt.ui.Flow
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Type
import net.aallyn.btt.ui.Well

/** Where giveaways are entered. */
private const val GIVEAWAYS = "https://trove.aallyn.net/giveaways"

@Composable
private fun Entry(label: String, active: Boolean, time: String, content: @Composable ColumnScope.() -> Unit) = Slab(edge = if (active) LocalAccent.current else Ink.Hairline) {
    Column(Modifier.weight(0.42f), Arrangement.spacedBy(Space.S1)) {
        Text(label, color = if (active) LocalAccent.current else Ink.Text, fontWeight = FontWeight.SemiBold)
        if (time.isNotEmpty()) Clocked(time)
    }
    Column(Modifier.weight(0.58f), Arrangement.spacedBy(Space.S1), content = content)
}

@Composable
internal fun BuffsSheet(model: HomeModel, daily: Boolean) {
    val current = model.schedules?.server?.let { if (daily) it.daily else it.weekly } ?: return
    val assets = LocalContext.current.assets
    var buffs by remember { mutableStateOf<List<Buff>?>(null) }
    LaunchedEffect(daily) { buffs = readBuffs(assets, daily) }
    val title = t("home.title_schedule", "title" to t(if (daily) "home.daily_name" else "home.weekly_name", "name" to t(current.name)))
    BttDialog(title, Glyph.Sun, { model.sheet = null }) {
        val all = buffs
        if (all == null) Note(Glyph.Clock, t("home.loading_rotations"))
        else Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(Space.S2)) {
            if (daily) all.forEachIndexed { i, buff -> BuffEntry(buff, t(buff.weekday), i == troveWeekday(model.now)) }
            else {
                val first = all.indexOfFirst { it.name == current.name }.coerceAtLeast(0)
                all.indices.forEach { i -> BuffEntry(all[(first + i) % all.size], if (i == 0) t("home.current_week") else t("home.week_num", "num" to i.toString()), i == 0) }
            }
        }
    }
}

@Composable
private fun BuffEntry(buff: Buff, label: String, active: Boolean) = Entry(label, active, if (active) t("home.active_now") else "") {
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S2), verticalAlignment = Alignment.CenterVertically) {
        BuffMark(buff)
        Text(t(buff.name), fontWeight = FontWeight.SemiBold)
    }
    buff.basic.forEach { Text(t(it), color = Ink.Muted, style = Type.Label) }
}

@Composable
internal fun UpcomingSheet(model: HomeModel, kind: Kind) {
    val schedules = model.schedules ?: return
    val now = model.now
    val card = cards(schedules, now).find { it.kind == kind } ?: return
    fun numbered(first: String, rest: String, i: Int) = if (i == 0) t(first) else t(rest, "num" to (i + 1).toString())
    BttDialog(t("home.upcoming_name_schedule", "name" to card.name), kind.glyph(), { model.sheet = null }) {
        LazyColumn(verticalArrangement = Arrangement.spacedBy(Space.S2)) {
            if (kind == Kind.Gardening) {
                val ahead = schedules.gardening?.ahead.orEmpty()
                items(ahead.size) { i ->
                    val harvest = ahead[i]
                    val time = if (harvest.start < now) inTime("home.ends_in_time", harvest.end, now) else inTime("home.starts_in_time", harvest.start, now)
                    Entry(numbered("home.next_cycle", "home.cycle_num", i), false, time) {
                        Text(t(harvest.name), color = Color(harvestColor(harvest.name)), fontWeight = FontWeight.SemiBold)
                        Text(Dates.range(harvest.start, harvest.end, Dates.DATE_TIME, model.zone), color = Ink.Muted, style = Type.Label)
                    }
                }
            } else {
                val ahead = (if (kind == Kind.Stampy) schedules.stampy else schedules.mana)?.ahead.orEmpty()
                items(ahead.size) { i ->
                    Entry(numbered("home.next_rotation", "home.rotation_num", i), false, inTime("home.starts_in_time", ahead[i].start, now)) {
                        Flow { ahead[i].biomes.forEach { BiomePill(it) } }
                    }
                }
            }
        }
    }
}

@Composable
internal fun D15Sheet(model: HomeModel) {
    val cycle = model.schedules?.d15 ?: return
    val now = model.now
    val zone = model.zone
    val days = byDay(cycle.ahead, now, zone)
    var day by rememberSaveable { mutableIntStateOf(0) }
    var realNames by rememberSaveable { mutableStateOf(false) }
    BttDialog(t("home.upcoming_d15_biomes"), Glyph.Globe, { model.sheet = null }) {
        Pills { days.forEachIndexed { i, (start, _) -> Pill(if (i == 0) t("home.today") else Dates.format(start, Dates.DAY_NAME, zone), i == day, { day = i }) } }
        Pill(t("home.toggle_biome_names"), realNames, { realNames = !realNames })
        val shown = days[day].second
        val list = rememberLazyListState()
        LaunchedEffect(day) { list.scrollToItem(shown.indexOfFirst { it.end > now }.coerceAtLeast(0)) }
        LazyColumn(state = list, verticalArrangement = Arrangement.spacedBy(Space.S2)) {
            items(shown) { rotation ->
                val current = now >= rotation.start && now < rotation.end
                Slab(Modifier.alpha(if (rotation.end <= now) 0.55f else 1f), if (current) Ink.Success else Ink.Hairline) {
                    Column(Modifier.weight(0.36f)) {
                        Text(Dates.range(rotation.start, rotation.end, Dates.CLOCK, zone), color = if (current) Ink.Success else Ink.Text, style = Type.Label, fontWeight = FontWeight.SemiBold)
                        if (current) Text(t("home.current"), color = Ink.Success, style = Type.Label)
                    }
                    Flow(Modifier.weight(0.64f)) { rotation.biomes.forEach { BiomePill(it, if (realNames) it.name else it.finalName) } }
                }
            }
        }
    }
}

@Composable
internal fun GiveawaysSheet(model: HomeModel) = BttDialog(t("home.giveaways.title"), Glyph.Gift, { model.sheet = null }) {
    Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(Space.S3)) {
        GiveawayGroup("home.giveaways.section_open_now", model.openGiveaways, "home.giveaways.no_ongoing") { OpenGiveaway(it, model.now) }
        GiveawayGroup("home.giveaways.section_upcoming", model.upcomingGiveaways, "home.giveaways.no_upcoming") {
            GiveawayCard(it) {
                if (it.starts > 0) Badge(inTime("home.giveaways.starts_in_time", it.starts, model.now), LocalAccent.current)
                GiveawayTimes(it, ended = false)
            }
        }
        GiveawayGroup("home.giveaways.section_recently_ended", model.endedGiveaways, "home.giveaways.no_recent") {
            GiveawayCard(it) {
                Flow {
                    if (it.winner.isEmpty()) Badge(t("home.giveaways.no_winner"), Ink.Muted) else Badge(t("home.giveaways.winner_name", "name" to it.winner), Ink.Success)
                    Badge(t("home.giveaways.entries_count", "count" to Dates.number(it.entries)), Ink.Muted)
                }
                GiveawayTimes(it, ended = true)
            }
        }
    }
}

@Composable
private fun GiveawayGroup(title: String, feed: Feed<Giveaway>, empty: String, row: @Composable (Giveaway) -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S2), verticalAlignment = Alignment.CenterVertically) {
        Text(t(title), Modifier.semantics { heading() }, fontWeight = FontWeight.SemiBold)
        Badge(feed.items.size.toString(), Ink.Muted)
    }
    when {
        feed.items.isNotEmpty() -> feed.items.forEach { row(it) }
        feed.loading -> Note(Glyph.Clock, t("home.giveaways.loading"))
        feed.failed -> Note(Glyph.Warning, t("home.giveaways.error"), bad = true)
        else -> Text(t(empty), color = Ink.Muted, style = Type.Label)
    }
}

@Composable
private fun GiveawayCard(giveaway: Giveaway, edge: Color = Ink.Hairline, content: @Composable ColumnScope.() -> Unit) = Well(edge = edge) {
    Column {
        Text(giveaway.prize, fontWeight = FontWeight.SemiBold)
        if (giveaway.title != giveaway.prize) Text(giveaway.title, color = Ink.Muted, style = Type.Label)
    }
    if (giveaway.description.isNotEmpty()) Text(giveaway.description, color = Ink.Muted)
    content()
}

@Composable
private fun OpenGiveaway(giveaway: Giveaway, now: Long) {
    val context = LocalContext.current
    val urgent = giveaway.urgent(now)
    GiveawayCard(giveaway, if (urgent) Ink.Danger else Ink.Hairline) {
        Flow {
            Badge(t("home.giveaways.entries_count", "count" to Dates.number(giveaway.entries)), Ink.Muted)
            Badge(odds(giveaway.entries), Ink.Muted)
            if (giveaway.ends > 0) Badge(inTime("home.ends_in_time", giveaway.ends, now), if (urgent) Ink.DangerText else Ink.Muted)
        }
        GiveawayTimes(giveaway, ended = false)
        BttButton(t("home.giveaways.enter_button"), { context.openUrl(GIVEAWAYS) }, glyph = Glyph.External, kind = ButtonKind.Primary)
    }
}

private fun odds(entries: Long): String {
    if (entries <= 0) return t("home.giveaways.odds_unknown")
    val format = NumberFormat.getInstance(Dates.locale).apply { minimumFractionDigits = 2; maximumFractionDigits = 2 }
    return t("home.giveaways.odds_percent", "percent" to format.format(100.0 / entries))
}

@Composable
private fun GiveawayTimes(giveaway: Giveaway, ended: Boolean) = Column(Modifier.padding(top = Space.S1)) {
    if (!ended) GiveawayTime("home.giveaways.starts_at", giveaway.starts)
    GiveawayTime(if (ended) "home.giveaways.ended_at" else "home.giveaways.ends_at", giveaway.ends)
}

@Composable
private fun GiveawayTime(label: String, at: Long) = Row(horizontalArrangement = Arrangement.spacedBy(Space.S1)) {
    Text(t(label), color = Ink.Muted, style = Type.Label)
    Text(Dates.full(at), style = Type.Label)
}
