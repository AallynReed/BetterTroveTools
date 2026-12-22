package net.aallyn.btt.calculators

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import java.math.BigDecimal
import java.math.RoundingMode
import java.text.DecimalFormat
import java.text.DecimalFormatSymbols
import java.util.Locale
import net.aallyn.btt.t
import net.aallyn.btt.ui.Badge
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttSlider
import net.aallyn.btt.ui.Chip
import net.aallyn.btt.ui.FieldBox
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.GlyphIcon
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Micro
import net.aallyn.btt.ui.NumberField
import net.aallyn.btt.ui.Radius
import net.aallyn.btt.ui.Select
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Surface
import net.aallyn.btt.ui.SwitchMark
import net.aallyn.btt.ui.TabItem
import net.aallyn.btt.ui.TabRow
import net.aallyn.btt.ui.Type
import net.aallyn.btt.ui.surface

/** Thousands commas and at most `decimals` places, as core's `grouped` prints them. */
private fun grouped(v: Double, decimals: Int): String =
    DecimalFormat("#,##0." + "#".repeat(decimals), DecimalFormatSymbols(Locale.US)).format(BigDecimal(v).setScale(decimals, RoundingMode.HALF_EVEN))

private fun plain(v: Double): String = if (v % 1.0 == 0.0) v.toLong().toString() else v.toString()

@Composable
fun CalculatorsScreen(model: CalculatorsModel, onShown: () -> Unit) {
    LaunchedEffect(model) { model.refreshTemplates() }
    val results = model.results
    if (results == null) {
        model.failure?.let { Text(it, Modifier.padding(Space.Surface), color = Ink.DangerText) }
        return
    }
    LaunchedEffect(Unit) { onShown() }

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val narrow = maxWidth < 600.dp
        val pinned = maxHeight >= 520.dp
        val side = if (narrow) Space.S2 else Space.Surface
        val tabs = listOf(
            TabItem("pr-tab", Glyph.Star, t("common.power_rank")),
            TabItem("mastery-tab", Glyph.Crown, t("calculators.mastery")),
            TabItem("mf-tab", Glyph.Gem, t("calculators.magic_find")),
            TabItem("light-tab", Glyph.Sun, t("common.light")),
        )
        val top: @Composable () -> Unit = {
            Column(verticalArrangement = Arrangement.spacedBy(Space.S3)) {
                TabRow(tabs, model.tab, model::selectTab, narrow, if (narrow) Modifier.fillMaxWidth() else Modifier)
                model.failure?.let { Text(it, color = Ink.DangerText) }
                Summary(model, results)
            }
        }
        Column {
            if (pinned) Column(Modifier.padding(start = side, end = side, top = Space.S2, bottom = Space.S2)) { top() }
            key(model.tab) {
                LazyVerticalGrid(
                    GridCells.Adaptive(280.dp),
                    Modifier.fillMaxSize(),
                    rememberLazyGridState(),
                    PaddingValues(side, if (pinned) Space.S1 else Space.S2, side, Space.S5),
                    verticalArrangement = Arrangement.spacedBy(Space.S3),
                    horizontalArrangement = Arrangement.spacedBy(Space.S4),
                ) {
                    if (!pinned) item(span = { GridItemSpan(maxLineSpan) }) { top() }
                    when (model.tab) {
                        "mastery-tab" -> mastery(model, results)
                        "mf-tab" -> {
                            stats(model, results, StatList.MagicFind)
                            item(key = "star") { StarChart(model, results) }
                        }
                        "light-tab" -> stats(model, results, StatList.Light)
                        else -> stats(model, results, StatList.PowerRank)
                    }
                }
            }
        }
    }
}

/** The total over a tab, in the tab's colour, with what it is made of and Reset. */
@Composable
private fun Summary(model: CalculatorsModel, results: Results) {
    val accent = LocalAccent.current
    val totals = results.totals
    val (caption, total, hue) = when (model.tab) {
        "mastery-tab" -> Triple("calculators.total_mastery_power_rank", grouped(totals.getJSONObject("mastery").getDouble("power_rank"), 3), Ink.Warning)
        "mf-tab" -> Triple("calculators.total_magic_find", grouped(totals.getJSONObject("magic_find").getDouble("total"), 3), accent)
        "light-tab" -> Triple("calculators.total_light", grouped(totals.getJSONObject("light").getDouble("total"), 3), Ink.Light)
        else -> Triple("calculators.total_power_rank", grouped(totals.getJSONObject("power_rank").getDouble("total"), 4), Ink.Warning)
    }
    Column(Modifier.fillMaxWidth().surface(hue.copy(alpha = 0.55f)).padding(Space.Surface), Arrangement.spacedBy(Space.S2)) {
        Row(horizontalArrangement = Arrangement.spacedBy(Space.S3), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), Arrangement.spacedBy(Space.S1)) {
                Micro(t(caption))
                Text(total, color = hue, style = Type.Display)
            }
            BttButton(t("calculators.reset_defaults"), { model.reset(model.tab) }, Modifier.widthIn(max = 180.dp), Glyph.RotateLeft)
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(Space.S2), verticalArrangement = Arrangement.spacedBy(Space.S2)) {
            when (model.tab) {
                "mastery-tab" -> totals.getJSONObject("mastery").let {
                    MasteryStat(it.getString("damage"), Glyph.Burst, t("calculators.damage"))
                    MasteryStat(it.getString("health"), Glyph.Heart, t("common.health"))
                    MasteryStat(it.getString("light"), Glyph.Sun, t("common.light"), Ink.Light)
                    MasteryStat(it.getString("magic_find"), Glyph.Gem, t("calculators.magic_find"))
                }
                "mf-tab" -> totals.getJSONObject("magic_find").let {
                    Chip(t("calculators.base_mf"), grouped(it.getDouble("flat"), 3))
                    Chip(t("calculators.bonus"), "+${plain(it.getDouble("bonus"))}%")
                    val star = starText(it.getDouble("star_flat"), it.getDouble("star_pct"))
                    if (star.isNotEmpty()) Chip(t("common.star_chart"), star)
                    if (it.getDouble("patron") > 1.0) Chip(t("common.patron"), "x${plain(it.getDouble("patron"))}")
                }
                "light-tab" -> totals.getJSONObject("light").let {
                    Chip(t("calculators.base_light"), grouped(it.getDouble("flat"), 4))
                    if (it.getDouble("bonus_pct") > 0.0) Chip(t("calculators.bonus"), "+${grouped(it.getDouble("bonus_pct"), 0)}%")
                }
                else -> totals.getJSONObject("power_rank").let {
                    Chip(t("calculators.mastery_pr"), grouped(it.getDouble("mastery"), 4))
                    if (it.getBoolean("patron")) Chip(t("common.patron"))
                }
            }
        }
    }
}

@Composable
private fun MasteryStat(value: String, glyph: Glyph, name: String, hue: Color = Ink.Text) {
    val shape = RoundedCornerShape(Radius.Control)
    Column(Modifier.clip(shape).background(Ink.Page).border(1.dp, Ink.Hairline, shape).padding(horizontal = Space.S3, vertical = Space.S2)) {
        Text(value, color = hue, style = Type.Heading, fontWeight = FontWeight.Bold)
        Row(horizontalArrangement = Arrangement.spacedBy(Space.S1), verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(glyph, 14.dp, Ink.Muted)
            Text(name, color = Ink.Muted, style = Type.Label)
        }
    }
}

private fun LazyGridScope.stats(model: CalculatorsModel, results: Results, list: StatList) {
    results.rows.getValue(list).forEach { row ->
        item(key = row.name, contentType = row.switch) {
            val (badge, color) = badge(list, row)
            val name = t(row.name)
            if (row.switch) {
                SwitchCard(name, badge, color, row.on) { model.setSwitch(list, row.name, it) }
            } else {
                NumberCard(name, badge, color, row.num, row.min, row.max, row.numberMax, row.step) { model.setNumber(list, row.name, it) }
            }
        }
        if (list == StatList.Light && row.name == "Ally") {
            item(key = "lilypad", contentType = true) {
                SwitchCard(t("calculators.blessing_of_the_lilypad"), "+15.5% ${t("common.light")}", Ink.Success, results.lilypad, model::setLilypad)
            }
        }
    }
}

@Composable
private fun badge(list: StatList, row: StatRow): Pair<String, Color> {
    val value = "val" to row.badge
    return when {
        list == StatList.PowerRank -> t("calculators.val_pr", value) to Ink.Warning
        row.multiplier -> t("calculators.val_multiplier", value) to Ink.Warning
        list == StatList.MagicFind -> if (row.percent) t("calculators.val_mf_c4ae44", value) to Ink.Success else t("calculators.val_mf", value) to LocalAccent.current
        else -> if (row.percent) t("calculators.val_light_6dd238", value) to Ink.Success else t("calculators.val_light", value) to LocalAccent.current
    }
}

private fun LazyGridScope.mastery(model: CalculatorsModel, results: Results) {
    item(key = "trove") {
        NumberCard(t("calculators.trove_mastery"), t("calculators.soft_cap_1000"), Ink.Muted, results.trove, 0.0, 1100.0, 2000.0, 1.0, model::setTrove)
    }
    item(key = "geode") {
        NumberCard(t("calculators.geode_mastery"), t("calculators.soft_cap_100"), Ink.Muted, results.geode, 0.0, 150.0, 200.0, 1.0, model::setGeode)
    }
}

@Composable
private fun SwitchCard(name: String, badge: String, color: Color, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().surface().toggleable(on, role = Role.Switch, onValueChange = onChange).padding(Space.Surface),
        Arrangement.spacedBy(Space.Control),
        Alignment.CenterVertically,
    ) {
        Text(name, Modifier.weight(1f), fontWeight = FontWeight.Medium)
        Badge(badge, color)
        SwitchMark(on)
    }
}

@Composable
private fun NumberCard(name: String, badge: String, color: Color, value: Double, min: Double, max: Double, numberMax: Double, step: Double, onChange: (Double) -> Unit) {
    BadgeCard(name, badge, color) {
        Row(horizontalArrangement = Arrangement.spacedBy(Space.Control), verticalAlignment = Alignment.CenterVertically) {
            BttSlider(name, value, min, max, step, onChange, Modifier.weight(1f))
            NumberField(name, value, 0.0, numberMax, onChange, Modifier.width(84.dp))
        }
    }
}

@Composable
private fun BadgeCard(name: String, badge: String, color: Color, content: @Composable ColumnScope.() -> Unit) {
    Surface {
        Row(horizontalArrangement = Arrangement.spacedBy(Space.S2), verticalAlignment = Alignment.CenterVertically) {
            Text(name, Modifier.weight(1f), fontWeight = FontWeight.Medium)
            Badge(badge, color)
        }
        content()
    }
}

private fun starText(flat: Double, pct: Double): String =
    listOfNotNull(if (flat > 0.0) "+${plain(flat)}" else null, if (pct > 0.0) "+${plain(pct)}%" else null).joinToString(" / ")

@Composable
private fun StarChart(model: CalculatorsModel, results: Results) {
    val status = remember { BringIntoViewRequester() }
    var focused by remember { mutableStateOf(false) }
    LaunchedEffect(model.star) { if (focused && model.star != Star.Empty) status.bringIntoView() }
    BadgeCard(t("common.star_chart"), t("calculators.mf_only"), Ink.Warning) {
        val load = t("common.load_saved_star_chart")
        Select(load, listOf("" to load) + model.templates.map { it.first to it.first }, model.template, model::pickTemplate, Modifier.fillMaxWidth())
        FieldBox(model.code, model::enterCode, Modifier.fillMaxWidth().onFocusChanged { focused = it.hasFocus }, t("calculators.paste_star_chart_build_code"), model.star == Star.Invalid)
        Box(Modifier.bringIntoViewRequester(status)) { StarStatus(model, results) }
    }
}

@Composable
private fun StarStatus(model: CalculatorsModel, results: Results) {
    when (val star = model.star) {
        Star.Empty -> {}
        Star.Parsing -> Text(t("file_manager.loading"), color = Ink.Muted, style = Type.Label)
        Star.Invalid -> Row(horizontalArrangement = Arrangement.spacedBy(Space.S1), verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(Glyph.Warning, 14.dp, Ink.DangerText)
            Text(t("common.invalid_build_code"), color = Ink.DangerText, style = Type.Label)
        }
        is Star.Parsed -> {
            val found = results.totals.getJSONObject("magic_find").let { starText(it.getDouble("star_flat"), it.getDouble("star_pct")) }
            val shown = found.ifEmpty { t("calculators.no_magic_find_stats_detected") }
            Text("${t("common.nodes")}: ${star.nodes}  |  ${t("calculators.magic_find")}: $shown", color = Ink.Muted, style = Type.Label)
        }
    }
}
