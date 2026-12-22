package net.aallyn.btt.gems

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import net.aallyn.btt.App
import net.aallyn.btt.Notices
import net.aallyn.btt.copyText
import net.aallyn.btt.t
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttSlider
import net.aallyn.btt.ui.CheckRow
import net.aallyn.btt.ui.Chip
import net.aallyn.btt.ui.FieldBox
import net.aallyn.btt.ui.Figure
import net.aallyn.btt.ui.Flow
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.GlyphIcon
import net.aallyn.btt.ui.Heading
import net.aallyn.btt.ui.Hinted
import net.aallyn.btt.ui.IconButton
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.Labelled
import net.aallyn.btt.ui.Line
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Micro
import net.aallyn.btt.ui.NumberField
import net.aallyn.btt.ui.Pager
import net.aallyn.btt.ui.Picture
import net.aallyn.btt.ui.Radius
import net.aallyn.btt.ui.Select
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Surface
import net.aallyn.btt.ui.Type
import net.aallyn.btt.ui.Well
import net.aallyn.btt.ui.surface
import net.aallyn.btt.writeDocument

private const val PER_PAGE = 15
private const val HEALTH_PER_PAGE = 10
private const val CSV_NAME = "gem_builds_export.csv"

private fun pages(count: Int, per: Int) = maxOf(1, (count + per - 1) / per)

@Composable
fun BuildsScreen(model: BuildsModel) {
    LaunchedEffect(model) { model.open() }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val side = if (maxWidth < 600.dp) Space.S2 else Space.Surface
        val pinned = maxHeight >= 460.dp
        if (maxWidth >= 760.dp) {
            Row(Modifier.padding(horizontal = side), Arrangement.spacedBy(Space.S4)) {
                List(Modifier.width(360.dp).fillMaxHeight()) { setup(model) }
                List(Modifier.weight(1f).fillMaxHeight()) {
                    item(key = "best") { Best(model) }
                    results(model)
                }
            }
        } else {
            Column {
                if (pinned) Column(Modifier.padding(start = side, end = side, bottom = Space.S2)) { Best(model) }
                List(Modifier.fillMaxSize().padding(horizontal = side)) {
                    if (!pinned) item(key = "best") { Best(model) }
                    setup(model)
                    results(model)
                }
            }
        }
    }
}

@Composable
private fun List(modifier: Modifier, content: LazyListScope.() -> Unit) =
    LazyColumn(modifier, contentPadding = PaddingValues(bottom = Space.S5), verticalArrangement = Arrangement.spacedBy(Space.S3), content = content)

/** The winner, kept in view while the inputs change. */
@Composable
private fun Best(model: BuildsModel) {
    val accent = LocalAccent.current
    val context = LocalContext.current
    val best = model.builds.firstOrNull()
    val precise = model.config.precise
    Column(
        Modifier.fillMaxWidth().surface(accent.copy(alpha = 0.55f))
            .clickable(best != null, t("gems.gem_builds.click_to_copy"), Role.Button) { best?.let { context.copyText(layoutText(it.layout), t("gems.gem_builds.copied_build_layout_to_clipboard")) } }
            .padding(Space.Surface),
        Arrangement.spacedBy(Space.S1),
    ) {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Micro(t("gems.gem_builds.top_build"))
            if (model.busy) Text(t("gems.gem_builds.calculating"), color = Ink.Warning, style = Type.Label)
        }
        Text(best?.let { layoutText(it.layout) } ?: "-", color = accent, style = Type.Title)
        if (best != null) {
            Flow {
                Chip(t("gems.gem_builds.coefficient"), Fmt.num(best.coefficient, precise))
                Chip(t("common.light"), Fmt.num(best.light, precise))
                Chip(t("gems.gem_builds.crit_dmg"), "${Fmt.dec(best.critDamage, 1, precise)}%")
            }
        }
    }
}

private fun LazyListScope.setup(model: BuildsModel) {
    item(key = "character") { Character(model) }
    item(key = "gear") { Gear(model) }
    item(key = "chart") { Chart(model) }
    item(key = "modifiers") { Modifiers(model) }
}

@Composable
private fun Character(model: BuildsModel) = Surface {
    Heading(Glyph.User, t("gems.gem_builds.character"))
    ClassPicker(model, t("gems.gem_builds.class"), model.config.character, model::pickClass)
    ClassPicker(model, t("gems.gem_builds.subclass"), model.config.subclass, model::pickSubclass)
}

@Composable
private fun ClassPicker(model: BuildsModel, name: String, value: String, onPick: (String) -> Unit) = Labelled(name) {
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S2), verticalAlignment = Alignment.CenterVertically) {
        val slug = model.classes.firstOrNull { it.first == value }?.second?.lowercase()?.replace(' ', '_')
        if (slug != null) Picture("classes/$slug.png", 40.dp)
        Select(name, model.classes.map { it.first to t(it.second) }, value, onPick, Modifier.weight(1f))
    }
}

@Composable
private fun Gear(model: BuildsModel) = Surface {
    val config = model.config
    Heading(Glyph.Crown, t("gems.gem_builds.build_gear"))
    val goal = t("gems.gem_builds.build_goal")
    Labelled(goal, hint = t("gems.gem_builds.choose_what_you_want_to_optimize_for_lig_b193c0")) {
        val goals = listOf("Light" to t("common.light"), "Farm" to t("gems.gem_builds.farm"), "Health" to t("common.health"))
        Select(goal, goals, config.buildType, { model.change { copy(buildType = it) } })
    }
    val food = t("gems.gem_builds.food")
    val none = t("common.none")
    Labelled(food) { Select(food, listOf("" to none) + model.foods.map { it.first to t(it.second) }, config.food, { model.change { copy(food = it) } }) }
    val ally = t("gems.gem_builds.ally")
    Labelled(ally) {
        val allies = listOf(BuildsConfig.NO_ALLY to none) + model.allies.filter { it.first != BuildsConfig.NO_ALLY }.map { it.first to t(it.second) }
        Select(ally, allies, config.ally, { model.change { copy(ally = it) } })
    }
    CheckRow(t("gems.gem_builds.blessing_of_the_lilypad"), config.allyBuff, { model.change { copy(allyBuff = it) } }, hint = t("gems.gem_builds.the_ally_buff_applied_on_top_of_your_lev_73283d"))
    if (config.buildType == "Farm") {
        val light = t("gems.gem_builds.current_base_light")
        Labelled(light, hint = t("gems.gem_builds.only_used_for_farm_builds_enter_your_cur_990e1f")) {
            NumberField(light, config.light, 0.0, 1e9, { model.change { copy(light = it) } }, Modifier.fillMaxWidth())
        }
    }
    if (!config.health) {
        val rolls = t("gems.gem_builds.gear_crit_damage_rolls")
        Labelled(rolls, hint = t("gems.gem_builds.how_many_of_your_gear_rolls_are_crit_dam_f442e1"), value = Fmt.js(config.critRolls)) {
            BttSlider(rolls, config.critRolls, 0.0, 3.0, 1.0, { model.change { copy(critRolls = it) } })
        }
        CheckRow(t("gems.gem_builds.face_slot_has_no_damage_stat"), config.noFace, { model.change { copy(noFace = it) } }, hint = t("gems.gem_builds.simulates_a_face_slot_without_damage_sta_9b332f"))
    }
}

@Composable
private fun Chart(model: BuildsModel) = Surface {
    Heading(Glyph.Star, t("common.star_chart"))
    val load = t("common.load_saved_star_chart")
    Labelled(t("gems.gem_builds.star_chart_build_code"), hint = t("gems.gem_builds.paste_your_saved_star_chart_code_here_th_ce37eb")) {
        Column(verticalArrangement = Arrangement.spacedBy(Space.S2)) {
            Select(load, listOf("" to load) + model.templates.map { it.first to it.first }, model.template, model::pickTemplate)
            FieldBox(model.config.starChart, { model.change { copy(starChart = it.trim()) } }, Modifier.fillMaxWidth(), t("gems.gem_builds.e_g_y29tymf0lmeky29t"), model.chart == ChartCode.Invalid)
        }
    }
    when (val chart = model.chart) {
        ChartCode.Empty -> {}
        ChartCode.Parsing -> Text(t("file_manager.loading"), color = Ink.Muted, style = Type.Label)
        ChartCode.Invalid -> Row(horizontalArrangement = Arrangement.spacedBy(Space.S1), verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(Glyph.Warning, 14.dp, Ink.DangerText)
            Text(t("common.invalid_build_code"), color = Ink.DangerText, style = Type.Label)
        }
        is ChartCode.Parsed -> Well {
            Text(t("gems.gem_builds.star_chart_loaded"), fontWeight = FontWeight.SemiBold)
            Text(t("gems.gem_builds.count_nodes_detected", "count" to chart.summary.nodes.toString()), color = Ink.Muted, style = Type.Label)
            chart.summary.stats.forEach {
                val parts = listOfNotNull(if (it.flat > 0) "+${Fmt.js(it.flat)}" else null, if (it.percent > 0) "+${Fmt.js(it.percent)}%" else null)
                Line(t(it.name), parts.joinToString(" / "), LocalAccent.current)
            }
            chart.summary.bounty?.let { percent ->
                CheckRow(
                    "${t("gems.gem_builds.bounty_hunt")}  +${Fmt.js(percent)}% ${t("gems.gem_builds.physical_and_magic_damage")}",
                    model.config.bountyHunt,
                    { model.change { copy(bountyHunt = it) } },
                    hint = t("gems.gem_builds.the_4_hour_buff_from_a_sundered_uplands_21319a"),
                )
            }
        }
    }
}

@Composable
private fun Modifiers(model: BuildsModel) = Surface {
    val config = model.config
    Hinted(t("gems.gem_builds.extra_toggles_for_temporary_buffs_and_ni_5f516b")) {
        Row(
            Modifier.weight(1f).clip(RoundedCornerShape(Radius.Control)).clickable(role = Role.Button, onClick = model::toggleModifiers).heightIn(min = 48.dp),
            Arrangement.spacedBy(Space.S2),
            Alignment.CenterVertically,
        ) {
            GlyphIcon(Glyph.Sliders, 16.dp, Ink.Muted)
            Text(t("gems.gem_builds.advanced_buffs_toggles"), Modifier.weight(1f), style = Type.Heading)
            GlyphIcon(if (model.modifiersOpen) Glyph.ChevronDown else Glyph.ChevronRight, 14.dp, Ink.Muted)
        }
    }
    if (model.modifiersOpen) {
        Text(t("gems.gem_builds.only_turn_these_on_if_they_are_active_in_926b9b"), color = Ink.Muted, style = Type.Label)
        CheckRow(t("gems.gem_builds.berserker_battler"), config.berserker, { model.change { copy(berserker = it) } }, hint = t("gems.gem_builds.treats_berserker_battler_as_active_while_1a800b"))
        CheckRow(t("gems.gem_builds.enlightened_litany"), config.litany, { model.change { copy(litany = it) } }, hint = t("gems.gem_builds.adds_the_light_from_enlightened_also_cal_4082d5"))
        CheckRow(t("gems.gem_builds.subclass_active"), config.subclassActive, { model.change { copy(subclassActive = it) } }, hint = t("gems.gem_builds.includes_the_passive_stats_from_your_cho_76a69d"))
    }
}

private fun LazyListScope.results(model: BuildsModel) {
    if (!model.tipsDismissed) item(key = "tips") { Tips(model) }
    item(key = "ranking") { Ranking(model) }
    if (!model.config.health && model.builds.isNotEmpty()) item(key = "health") { Health(model) }
}

@Composable
private fun Tips(model: BuildsModel) = Surface {
    Heading(Glyph.Sun, t("gems.gem_builds.quick_tips")) { IconButton(Glyph.Close, t("gems.gem_builds.hide_tips"), onClick = model::dismissTips) }
    listOf("native.gems.tap_a_build", "gems.gem_builds.star_chart_bonuses_can_change_the_winnin_d046d4", "gems.gem_builds.farm_builds_use_your_current_base_light_ec5d9f").forEach {
        Text("\u2022 ${t(it)}", color = Ink.Muted, style = Type.Label)
    }
}

@Composable
private fun Ranking(model: BuildsModel) = Surface {
    val context = LocalContext.current
    val precise = model.config.precise
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        val builds = model.builds
        if (builds.isEmpty()) return@rememberLauncherForActivityResult Notices.show(t("gems.gem_builds.no_builds_available_to_export"), error = true)
        App.scope.launch {
            try {
                Notices.show(t("gems.gem_builds.builds_exported_saved_to_path", "path" to context.writeDocument(uri, buildsCsv(builds, precise))))
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Notices.show("${t("gems.gem_builds.export_csv_failed")} ${e.message}", error = true)
            }
        }
    }
    Heading(Glyph.List, "${t("gems.gem_builds.builds")}: ${model.builds.size}")
    CheckRow(t("gems.gem_builds.high_precision_decimals"), precise, { model.change { copy(precise = it) } }, hint = t("gems.gem_builds.shows_up_to_8_decimals_on_every_number_i_75304e"))
    HorizontalDivider(color = Ink.Hairline)
    val failure = model.failure
    when {
        failure != null -> {
            Text(failure, color = Ink.DangerText)
            BttButton(t("common.retry"), model::open)
        }
        model.builds.isEmpty() -> Text(t(if (model.busy) "gems.gem_builds.crunching_math" else "gems.gem_builds.no_builds_generated_check_your_config"), color = Ink.Muted)
        else -> {
            var open by remember(model.builds) { mutableStateOf<Int?>(1) }
            Column {
                model.builds.drop(model.page * PER_PAGE).take(PER_PAGE).forEach { build ->
                    BuildRow(model.builds, build, precise, model.config.health, open == build.rank) { open = if (open == build.rank) null else build.rank }
                }
            }
            Flow(Modifier.fillMaxWidth()) {
                Pager(model.page, pages(model.builds.size, PER_PAGE)) { model.page = it }
                BttButton(t("gems.gem_builds.export_to_csv"), { save.launch(CSV_NAME) }, glyph = Glyph.Download)
            }
        }
    }
}

@Composable
private fun BuildRow(builds: List<Build>, build: Build, precise: Boolean, health: Boolean, open: Boolean, onToggle: () -> Unit) {
    val accent = LocalAccent.current
    val context = LocalContext.current
    val shape = RoundedCornerShape(Radius.Control)
    val best = build.rank == 1
    Column(Modifier.fillMaxWidth().clip(shape).background(if (best) accent.copy(alpha = 0.10f) else if (open) Ink.Raised.copy(alpha = 0.5f) else Ink.Panel).animateContentSize()) {
        Row(
            Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onToggle).heightIn(min = 48.dp).padding(horizontal = Space.S2, vertical = 6.dp),
            Arrangement.spacedBy(Space.S2),
            Alignment.CenterVertically,
        ) {
            Text("${build.rank}", Modifier.widthIn(min = 22.dp), color = Ink.Muted, style = Type.Label)
            Text(layoutText(build.layout), Modifier.weight(1f))
            Column(horizontalAlignment = Alignment.End) {
                Text(Fmt.num(build.coefficient, precise), fontWeight = FontWeight.Bold)
                if (best) Text(t("gems.gem_builds.best"), color = accent, style = Type.Label, fontWeight = FontWeight.Bold)
                else Text("-${Fmt.dec(gap(builds[0].coefficient, build.coefficient), 3, precise)}%", color = Ink.DangerText, style = Type.Label)
            }
            GlyphIcon(if (open) Glyph.ChevronDown else Glyph.ChevronRight, 12.dp, Ink.Muted)
        }
        if (open) {
            Column(Modifier.padding(start = Space.S3, end = Space.S3, bottom = Space.S3), Arrangement.spacedBy(Space.S2)) {
                Text(verdict(builds, build, precise), color = Ink.Muted, style = Type.Label)
                Text(t("gems.gem_builds.layout_legend"), color = Ink.Muted, style = Type.Label)
                layoutGroups(build.layout, health).forEach { group -> Line(group.name, group.boosts.joinToString(" \u00b7 ") { "${it.first} ${it.second}" }) }
                HorizontalDivider(color = Ink.Hairline)
                figures(build, precise).forEach { (name, value) -> Line(name, value) }
                Flow {
                    BttButton(t("native.gems.copy_build_layout"), { context.copyText(layoutText(build.layout), t("gems.gem_builds.copied_build_layout_to_clipboard")) }, glyph = Glyph.Copy)
                    BttButton(t("native.gems.copy_coefficient"), { context.copyText(Fmt.js(build.coefficient), t("gems.gem_builds.copied_coefficient_to_clipboard")) }, glyph = Glyph.Copy)
                    BttButton(t("native.gems.copy_all_stats"), { context.copyText(statBlock(build, precise), t("gems.gem_builds.copied_all_stats_to_clipboard")) }, glyph = Glyph.List)
                }
            }
        }
    }
}

@Composable
private fun Health(model: BuildsModel) = Surface {
    val config = model.config
    val precise = config.precise
    val accent = LocalAccent.current
    Heading(Glyph.Heart, t("gems.gem_builds.health_optimizer"))
    Hinted(t("gems.gem_builds.health_optimizer_help")) { Text(t("gems.gem_builds.health_optimizer_lead"), Modifier.weight(1f), color = Ink.Muted, style = Type.Label) }
    Micro(t("gems.gem_builds.your_gear"))
    Column {
        CheckRow(t("gems.gem_builds.critical_hit_on_weapon"), config.weaponCrit, { model.change { copy(weaponCrit = it) } })
        CheckRow(t("gems.gem_builds.critical_hit_on_ring"), config.ringCrit, { model.change { copy(ringCrit = it) } })
        CheckRow(t("gems.gem_builds.max_health_pct_on_hat"), config.hatHealth, { model.change { copy(hatHealth = it) } })
        CheckRow(t("gems.gem_builds.max_health_pct_on_face"), config.faceHealth, { model.change { copy(faceHealth = it) } })
    }
    val plan = model.health
    val best = plan?.results?.firstOrNull()
    if (plan == null || best == null) {
        Text(t(if (model.busy) "gems.gem_builds.crunching_math" else "gems.gem_builds.no_split_reaches_100_critical_hit"), color = Ink.Muted)
        return@Surface
    }
    Well(edge = accent.copy(alpha = 0.45f)) {
        spareStats(best).forEach { (name, gems) -> Line(name, gems) }
        plan.baseCritHit?.let { Text(t("gems.gem_builds.before_gems_you_have_n_critical_hit", "n" to Fmt.num(it, precise)), color = Ink.Muted, style = Type.Label) }
        Flow {
            Figure(t("gems.gem_builds.max_health"), Fmt.int(best.health, precise))
            Figure(t("gems.gem_builds.crit_hit"), "${Fmt.num(best.critHit, precise)}%")
            Figure(t("gems.gem_builds.flat_health"), Fmt.int(best.flatHealth, precise))
            Figure(t("gems.gem_builds.health_pct"), "${Fmt.num(best.healthPercent, precise)}%")
        }
    }
    Hinted(t("gems.gem_builds.spare_stat_help")) { Micro(t("gems.gem_builds.spare_stat"), modifier = Modifier.weight(1f)) }
    Column(verticalArrangement = Arrangement.spacedBy(Space.S1)) {
        plan.results.drop(model.healthPage * HEALTH_PER_PAGE).take(HEALTH_PER_PAGE).forEach { HealthRow(plan.results[0], it, precise) }
    }
    Pager(model.healthPage, pages(plan.results.size, HEALTH_PER_PAGE)) { model.healthPage = it }
    Text(t("gems.gem_builds.assumes_every_dragon_full_mastery_and_a_club"), color = Ink.Muted, style = Type.Label)
}

/** Where the spare stat goes, as `(stat, gems)`. */
private fun spareStats(row: HealthBuild): List<Pair<String, String>> = listOf<Pair<String, (Split) -> Double>>(
    "gems.gem_builds.stat_crit_hit" to { it.critHit },
    "gems.gem_builds.stat_max_health" to { it.health },
    "gems.gem_builds.stat_max_health_pct" to { it.healthPercent },
).mapNotNull { (name, pick) ->
    val gems = listOf(row.empowered to "gems.gem_builds.group_empowered", row.lesser to "gems.gem_builds.group_lesser").filter { pick(it.first) != 0.0 }
    if (gems.isEmpty()) null else t(name) to gems.joinToString(" \u00b7 ") { (split, group) -> "${Fmt.js(pick(split))} ${t(group)}" }
}

@Composable
private fun HealthRow(best: HealthBuild, row: HealthBuild, precise: Boolean) {
    val accent = LocalAccent.current
    val first = row.rank == 1
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.Control)).background(if (first) accent.copy(alpha = 0.10f) else Ink.Panel).padding(horizontal = Space.S2, vertical = 6.dp),
        Arrangement.spacedBy(Space.S2),
        Alignment.CenterVertically,
    ) {
        Text("${row.rank}", Modifier.widthIn(min = 22.dp), color = Ink.Muted, style = Type.Label)
        Column(Modifier.weight(1f)) {
            Text(row.layout)
            Text(
                "${t("gems.gem_builds.crit_hit")} ${Fmt.num(row.critHit, precise)}% \u00b7 ${t("gems.gem_builds.flat_health")} ${Fmt.int(row.flatHealth, precise)} \u00b7 ${t("gems.gem_builds.health_pct")} ${Fmt.num(row.healthPercent, precise)}",
                color = Ink.Muted,
                style = Type.Label,
            )
        }
        Column(horizontalAlignment = Alignment.End) {
            Text(Fmt.int(row.health, precise), fontWeight = FontWeight.Bold)
            if (first) Text(t("gems.gem_builds.best"), color = accent, style = Type.Label, fontWeight = FontWeight.Bold)
            else Text("-${Fmt.dec(gap(best.health, row.health), 3, precise)}%", color = Ink.DangerText, style = Type.Label)
        }
    }
}
