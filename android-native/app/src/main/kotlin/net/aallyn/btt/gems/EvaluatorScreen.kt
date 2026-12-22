package net.aallyn.btt.gems

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import net.aallyn.btt.t
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.ButtonKind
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
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Micro
import net.aallyn.btt.ui.Picture
import net.aallyn.btt.ui.Segments
import net.aallyn.btt.ui.Select
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Surface
import net.aallyn.btt.ui.Type
import net.aallyn.btt.ui.Well
import net.aallyn.btt.ui.surface
import net.aallyn.btt.ui.well
import org.json.JSONObject

private const val E = "gems.gem_evaluator"
private const val DOT = " \u00b7 "
private val RECIPES = listOf("bound_brilliance", "heart_of_darkness", "water_gem_dust", "air_gem_dust", "fire_gem_dust", "diamond_dragonite", "titan_soul", "flux")

private fun number3(v: Double) = Fmt.locale(v, 0, 3, true)

private fun gemPicture(type: Int, light: Boolean = false) = when {
    light -> "gems/gem_types/$type/elements/4.png"
    type == 2 -> "gems/misc/empowered.png"
    else -> "gems/misc/lesser.png"
}

@Composable
fun EvaluatorScreen(model: EvaluatorModel) {
    LaunchedEffect(model) { model.open() }
    val lookups = model.lookups
    if (lookups == null) {
        Column(Modifier.padding(Space.Surface), Arrangement.spacedBy(Space.S3)) {
            val failure = model.failure
            if (failure == null) {
                Text(t("file_manager.loading"), color = Ink.Muted)
            } else {
                Text(failure, color = Ink.DangerText)
                BttButton(t("common.retry"), model::open)
            }
        }
        return
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        if (maxWidth >= 760.dp) {
            Row(Modifier.padding(horizontal = Space.Surface), Arrangement.spacedBy(Space.S4)) {
                Page(Modifier.weight(0.45f)) {
                    item(key = "form") { Form(model, lookups) }
                    history(model, lookups)
                }
                Page(Modifier.weight(0.55f)) { results(model, lookups) }
            }
        } else {
            val list = rememberLazyListState()
            val shown: Any? = model.fullResult ?: model.simpleResult
            // Only a result that arrives while the page is open moves it.
            var seen by remember { mutableStateOf(shown) }
            LaunchedEffect(shown) {
                if (shown != null && shown !== seen) list.animateScrollToItem(if (model.compared.any { it != null }) 2 else 1)
                seen = shown
            }
            Page(Modifier.padding(horizontal = Space.S2), list) {
                item(key = "form") { Form(model, lookups) }
                results(model, lookups)
                history(model, lookups)
            }
        }
    }
}

@Composable
private fun Page(modifier: Modifier, state: LazyListState = rememberLazyListState(), content: LazyListScope.() -> Unit) =
    LazyColumn(modifier, state, PaddingValues(bottom = Space.S5), verticalArrangement = Arrangement.spacedBy(Space.S3), content = content)

@Composable
private fun NumberBox(name: String, value: String, onChange: (String) -> Unit, modifier: Modifier = Modifier, placeholder: String = "") = FieldBox(
    value,
    { typed -> onChange(typed.replace(',', '.').filter { it.isDigit() || it == '.' }) },
    modifier.fillMaxWidth().semantics { contentDescription = name },
    placeholder,
    keyboard = KeyboardType.Decimal,
)

@Composable
private fun Form(model: EvaluatorModel, lookups: Lookups) = Surface {
    val focus = LocalFocusManager.current
    Segments(listOf("simple" to t("$E.simple_evaluator"), "full" to t("$E.full_evaluator")), if (model.full) "full" else "simple", { model.setMode(it == "full") }, Modifier.fillMaxWidth())
    Heading(Glyph.Search, t("common.gem_evaluator"))
    Text(t(if (model.full) "$E.back_calculate_a_gem_s_quality_from_its_15455d" else "$E.estimate_gem_quality_using_only_power_ra_f90ece"), color = Ink.Muted)
    val gem = if (model.full) model.gem else model.simpleGem
    val edit: (GemEntry) -> Unit = { if (model.full) model.edit(it) else model.simpleGem = it }
    fun options(table: List<Pair<Int, String>>) = table.map { (id, name) -> id.toString() to t(name) }
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S2)) {
        Labelled(t("common.type"), Modifier.weight(1f)) { Select(t("common.type"), options(lookups.types), gem.type.toString(), { edit(gem.copy(type = it.toInt())) }) }
        Labelled(t("common.rarity"), Modifier.weight(1f)) { Select(t("common.rarity"), options(lookups.tiers), gem.tier.toString(), { edit(gem.copy(tier = it.toInt())) }) }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S2)) {
        if (!model.full) Labelled(t("common.power_rank"), Modifier.weight(1f)) { NumberBox(t("common.power_rank"), model.powerRank, { model.powerRank = it }) }
        Labelled(t("common.level"), Modifier.weight(1f)) { NumberBox(t("common.level"), gem.level, { edit(gem.copy(level = it)) }) }
    }
    if (model.full) Stats(model, lookups)
    BttButton(if (model.evaluating) "\u2026" else t("$E.calculate_gem"), {
        focus.clearFocus()
        model.submit()
    }, Modifier.fillMaxWidth(), kind = ButtonKind.Primary, enabled = !model.evaluating)
}

@Composable
private fun Stats(model: EvaluatorModel, lookups: Lookups) {
    val gem = model.gem
    gem.stats.forEachIndexed { i, stat ->
        fun change(next: StatEntry) = model.edit(gem.copy(stats = gem.stats.mapIndexed { at, old -> if (at == i) next else old }))
        val taken = gem.stats.filterIndexed { at, _ -> at != i }.mapNotNull { it.kind }
        val none = "(${t("$E.select_stat")})"
        val kinds = listOf("" to none) + lookups.statTypes.filter { it.first <= EvaluatorModel.LIGHT && it.first !in taken }.map { (id, name) -> id.toString() to t(name) }
        Column(verticalArrangement = Arrangement.spacedBy(Space.S1)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(Space.S2), Alignment.CenterVertically) {
                NumberBox(t("$E.stat_value"), stat.value, { change(stat.copy(value = it)) }, Modifier.weight(1f), t("$E.stat_value"))
                Select(none, kinds, stat.kind?.toString().orEmpty(), { change(stat.copy(kind = it.toIntOrNull())) }, Modifier.weight(1.3f))
            }
            val range = model.ranges[i]
            if (range != null && stat.kind != null) {
                val (min, max) = range
                val value = Fmt.number(stat.value)
                val outside = stat.value.isNotBlank() && value != 0.0 && (value < min || value > max)
                Row(Modifier.fillMaxWidth()) {
                    Text("${t("$E.typical_range")}: ${number3(min)} - ${number3(max)}", Modifier.weight(1f), color = if (outside) Ink.Warning else Ink.Muted, style = Type.Label)
                    if (value > 0 && max > min) Text("${Fmt.fixed(((value - min) / (max - min) * 100).coerceIn(0.0, 100.0), 0)}%", style = Type.Label)
                }
            }
        }
    }
    Hinted(t("$E.extra_containers_behind_each_stat_in_the_baf599")) {
        Text("${t("$E.guessed_proc_spread")}: ${gem.stats.joinToString(" / ") { it.extra.toString() }}", Modifier.weight(1f), style = Type.Label)
    }
    BttButton(if (model.guessing) "\u2026" else t("$E.guess_stats"), { model.guess() }, enabled = gem.valued && !model.guessing)
}

private fun LazyListScope.results(model: EvaluatorModel, lookups: Lookups) {
    val comparing = model.compared.any { it != null }
    if (comparing) item(key = "compare") { Compare(model, lookups) }
    val data = if (model.full) model.fullResult?.data else model.simpleResult
    val found = data?.getJSONArray("results").objects()
    if (found.isEmpty() && !comparing) {
        item(key = "hint") {
            Surface { Text(t(if (model.full) "$E.enter_your_gem_details_and_calculate_to_da8e61" else "$E.enter_power_rank_and_level_to_estimate_p_200b3f"), color = Ink.Muted) }
        }
    }
    val best = data?.optJSONObject("best_match")
    items(found) { result ->
        val top = best != null && best.getInt("type") == result.getInt("type") && (model.full || best.getInt("tier") == result.getInt("tier"))
        Column(
            Modifier.fillMaxWidth().surface(if (top) LocalAccent.current.copy(alpha = 0.55f) else Ink.Hairline).padding(Space.Surface),
            Arrangement.spacedBy(Space.S3),
        ) { if (model.full) Full(model, result) else Simple(result) }
    }
}

@Composable
private fun Simple(r: JSONObject) {
    val picture = gemPicture(r.getInt("type"))
    Titled(picture, "${t(r.text("tier_name"))} ${t(r.text("type_name"))}", "${t("common.level")} ${r.getInt("level")}")
    Flow {
        Figure(t("$E.power_rank_range"), "${number3(r.getDouble("min_power_rank"))} - ${number3(r.getDouble("max_power_rank"))}")
        Figure(t("$E.estimated_quality"), "${Fmt.fixed(r.getDouble("quality_percent"), 2)}%")
    }
    if (!r.getBoolean("is_within_range")) Text(t("$E.input_warning"), color = Ink.Warning, style = Type.Label)
    Focuses(r.getJSONObject("focus_totals"), picture)
}

@Composable
private fun Titled(picture: String, title: String, below: String, extra: String = "", modifier: Modifier = Modifier) =
    Row(modifier, Arrangement.spacedBy(Space.S3), Alignment.CenterVertically) {
        Picture(picture, 36.dp)
        Column {
            Text(title, fontWeight = FontWeight.Bold)
            Text(below, color = Ink.Muted, style = Type.Label)
            if (extra.isNotEmpty()) Text(extra, color = Ink.Muted, style = Type.Label)
        }
    }

@Composable
private fun Full(model: EvaluatorModel, r: JSONObject) {
    val stats = r.getJSONArray("stats").objects()
    val picture = gemPicture(r.getInt("type"), stats.any { it.getInt("type") == EvaluatorModel.LIGHT })
    val rank = Fmt.js(r.getDouble("calculated_power_rank"))
    val restriction = r.text("restriction_name")
    val about = listOf("${t("common.element")}: ${t(r.text("element_name"))}") + if (restriction.isEmpty()) emptyList() else listOf("${t("common.restriction")}: ${t(restriction)}")
    Titled(picture, t(r.text("type_name")), about.joinToString(DOT))
    Flow {
        Figure(t("$E.quality"), "${Fmt.fixed(r.getDouble("quality_percent"), 2)}%")
        Figure(t("common.power_rank"), rank)
    }
    Flow {
        BttButton(t("$E.pin_a"), { model.pinResult(0) })
        BttButton(t("$E.pin_b"), { model.pinResult(1) })
    }
    if (r.getBoolean("has_issues")) {
        Well(edge = Ink.Warning.copy(alpha = 0.5f)) {
            Text(t("$E.input_warning"), color = Ink.Warning, fontWeight = FontWeight.Bold)
            r.getJSONArray("issues").strings().forEach { Text(t(it), style = Type.Label) }
        }
    }
    StatTable(stats)
    model.next?.takeIf { it.getJSONArray("per_stat").length() > 0 }?.let { NextFocus(it) }
    val totals = r.getJSONObject("focus_totals")
    r.optJSONObject("headline_cost")?.takeIf { plans(totals).any { plan -> plan.getInt("total") > 0 } }?.let {
        Text("${t("$E.total_to_perfect")} (${t(it.text("label"))}): ${it.getInt("total")} ${t("$E.focuses")}", style = Type.Label)
    }
    Focuses(totals, picture)
    Math(r, stats, rank)
}

@Composable
private fun StatTable(stats: List<JSONObject>) = Column(verticalArrangement = Arrangement.spacedBy(Space.S2)) {
    @Composable
    fun RowScope.cell(text: String, weight: Float, head: Boolean = false, first: Boolean = false) = Text(
        text,
        Modifier.weight(weight),
        color = if (head) Ink.Muted else Ink.Text,
        style = if (head) Type.Label else Type.Body,
        textAlign = if (first) TextAlign.Start else TextAlign.End,
    )
    Hinted(t("$E.each_stat_starts_with_one_container_and_562286")) { Text(t("$E.stat"), Modifier.weight(1f), fontWeight = FontWeight.SemiBold) }
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S2)) {
        cell("", 3f, head = true, first = true)
        cell(t("$E.value"), 2f, head = true)
        cell(t("$E.containers"), 2.3f, head = true)
        cell(t("$E.quality"), 2f, head = true)
    }
    HorizontalDivider(color = Ink.Hairline)
    stats.forEach {
        Row(horizontalArrangement = Arrangement.spacedBy(Space.S2)) {
            cell(t(it.text("display_name")), 3f, first = true)
            cell(number3(it.getDouble("entered_value")), 2f)
            cell(it.getInt("containers").toString(), 2.3f)
            cell("${Fmt.fixed(it.getDouble("quality_percent"), 2)}%", 2f)
        }
        if (!it.getBoolean("is_within_range")) {
            Row(horizontalArrangement = Arrangement.spacedBy(Space.S1), verticalAlignment = Alignment.CenterVertically) {
                GlyphIcon(Glyph.Warning, 14.dp, Ink.Warning)
                Text(t("$E.this_stat_is_outside_the_valid_range_for_82e87b"), color = Ink.Warning, style = Type.Label)
            }
        }
    }
}

@Composable
private fun NextFocus(next: JSONObject) {
    @Composable
    fun pick(key: String, title: String, gain: (JSONObject) -> String, after: (JSONObject) -> String) {
        val best = next.optJSONObject(key) ?: return
        Well {
            Text(t(title), color = Ink.Muted, style = Type.Label)
            Text(t(best.text("stat_display_name")), fontWeight = FontWeight.Bold)
            Row(horizontalArrangement = Arrangement.spacedBy(Space.S2)) {
                Text(gain(best), color = Ink.Success, fontWeight = FontWeight.Bold)
                Text("\u2192 ${after(best)}", color = Ink.Muted)
            }
        }
    }
    Heading(Glyph.Burst, t("$E.best_stat_to_focus_next"))
    pick("best_for_quality", "$E.biggest_quality_lift", { "+${Fmt.js(it.getDouble("quality_gain_percent"))}%" }, { "${Fmt.fixed(it.getDouble("resulting_quality_percent"), 2)}%" })
    val rank = t("$E.pr")
    pick("best_for_power_rank", "$E.biggest_power_rank_lift", { "+${Fmt.js(it.getDouble("pr_gain"))} $rank" }, { Fmt.js(it.getDouble("resulting_power_rank")) })
}

private fun plans(totals: JSONObject) = listOf("optimized_all", "optimized_precise_rough", "rough_only").mapNotNull(totals::optJSONObject)

@Composable
private fun Focuses(totals: JSONObject, picture: String) {
    Text(t("$E.focuses_to_finish_upgrading"), fontWeight = FontWeight.SemiBold)
    val plans = plans(totals)
    if (plans.none { it.getInt("total") > 0 }) return Titled(picture, t("$E.no_more_focuses_needed"), t("$E.this_gem_is_already_fully_upgraded_for_t_4a2e23"))
    plans.forEach { plan ->
        Well {
            Row(Modifier.fillMaxWidth()) {
                Text(t(plan.text("label")), Modifier.weight(1f), fontWeight = FontWeight.Bold)
                Text("${plan.getInt("total")} ${t("$E.focuses")}", color = Ink.Muted, style = Type.Label)
            }
            Flow {
                listOf("superior" to 3, "precise" to 2, "rough" to 1).forEach { (key, image) ->
                    val count = plan.getInt(key)
                    if (count > 0) Item("gems/augments/$image.png", "$count ${t(titled(key))}")
                }
            }
            val recipes = plan.getJSONObject("recipe_totals")
            Flow {
                RECIPES.forEach { key ->
                    val amount = recipes.optDouble(key, 0.0)
                    if (amount > 0) Item("gems/misc/items/$key.png", "${number3(amount)} ${t(titled(key))}")
                }
            }
        }
    }
}

private fun titled(key: String) = key.split('_').joinToString(" ") { it.replaceFirstChar(Char::uppercaseChar) }

@Composable
private fun Item(picture: String, text: String) = Row(Modifier.well().padding(horizontal = Space.S2, vertical = Space.S1), Arrangement.spacedBy(Space.S1), Alignment.CenterVertically) {
    Picture(picture, 18.dp)
    Text(text, style = Type.Label)
}

@Composable
private fun Math(r: JSONObject, stats: List<JSONObject>, rank: String) {
    var open by rememberSaveable { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().clickable(role = Role.Button) { open = !open }.heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(t("$E.how_was_this_computed"), Modifier.weight(1f), fontWeight = FontWeight.SemiBold)
        GlyphIcon(if (open) Glyph.ChevronDown else Glyph.ChevronRight, 14.dp, Ink.Muted)
    }
    if (!open) return
    fun percent(stat: JSONObject) = "${Fmt.fixed(stat.getDouble("progress") * 100, 2)}%"
    Text(t("$E.quality_is_the_average_of_each_stat_s_no_a6a7f0"), style = Type.Label)
    stats.forEach {
        Text("${t(it.text("display_name"))}: ${t("$E.value_f32b67")} ${number3(it.getDouble("entered_value"))} \u2192 ${t("$E.progress")} ${percent(it)} (${t("$E.containers_642b5c")}: ${it.getInt("containers")})", style = Type.Label)
    }
    val parts = stats.joinToString(" + ") { "${percent(it)}\u00d7${it.getInt("containers")}" }
    Text("${t("$E.overall")}: ($parts) / ${stats.sumOf { it.getInt("containers") }} = ${Fmt.fixed(r.getDouble("quality_percent"), 2)}%", style = Type.Label)
    Text("${t("common.power_rank")}: ${t("$E.base")} + ${t("$E.level_increments")} + ${t("$E.per_stat_contributions")} = $rank", style = Type.Label)
}

private fun Lookups.about(summary: JSONObject) =
    "${t(tiers.named(summary.optInt("tier")).orEmpty())}$DOT${t(summary.text("type_name"))}$DOT${t("$E.lv")} ${Fmt.js(summary.optDouble("level", 0.0))}"

private fun rankOf(summary: JSONObject) = summary.optDouble("calculated_power_rank", 0.0)

private fun qualityOf(summary: JSONObject) = summary.optDouble("quality_percent", 0.0)

@Composable
private fun Compare(model: EvaluatorModel, lookups: Lookups) = Surface {
    val (a, b) = model.compared
    Heading(Glyph.Sliders, t("$E.compare")) {
        IconButton(Glyph.RotateLeft, t("$E.swap_a_and_b"), Ink.Text, a != null && b != null, model::swap)
        IconButton(Glyph.Close, t("$E.close_compare"), onClick = model::closeCompare)
    }
    listOf(Triple("A", a, "$E.pin_a_gem_to_slot_a"), Triple("B", b, "$E.pin_a_gem_to_slot_b")).forEach { (name, entry, empty) ->
        Well {
            Micro(name)
            val summary = entry?.getJSONObject("summary")
            if (summary == null) Text(t(empty), color = Ink.Muted, style = Type.Label)
            else Titled(gemPicture(summary.optInt("type")), "${Fmt.fixed(qualityOf(summary), 2)}%$DOT${t("$E.pr")} ${Fmt.js(rankOf(summary))}", lookups.about(summary))
        }
    }
    if (a == null || b == null) return@Surface
    val from = a.getJSONObject("summary")
    val to = b.getJSONObject("summary")
    val quality = Fmt.fixed(qualityOf(to) - qualityOf(from), 2).toDouble()
    val rank = rankOf(to) - rankOf(from)
    @Composable
    fun change(name: String, value: Double, unit: String) = Row(horizontalArrangement = Arrangement.spacedBy(Space.S2)) {
        Text(name, color = Ink.Muted)
        Text("${if (value >= 0) "+" else ""}${Fmt.js(value)}$unit", color = if (value >= 0) Ink.Success else Ink.DangerText, fontWeight = FontWeight.Bold)
    }
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S5)) {
        change(t("$E.quality"), quality, "%")
        change(t("$E.pr"), rank, "")
    }
}

private fun LazyListScope.history(model: EvaluatorModel, lookups: Lookups) {
    item(key = "history") {
        Surface {
            val any = model.history.isNotEmpty()
            Heading(Glyph.RotateLeft, t("$E.recent_gems")) { if (any) IconButton(Glyph.Trash, t("$E.clear_history"), onClick = model::forgetAll) }
            Text(t(if (any) "native.gems.tap_to_evaluate_again" else "$E.evaluate_a_gem_to_save_it_here"), color = Ink.Muted, style = Type.Label)
        }
    }
    items(model.history, key = { "gem ${it.text("hash")}" }) { entry ->
        val summary = entry.getJSONObject("summary")
        Row(Modifier.fillMaxWidth().surface().clickable(role = Role.Button) { model.restore(entry) }.padding(start = Space.S3), verticalAlignment = Alignment.CenterVertically) {
            Titled(
                gemPicture(summary.optInt("type")),
                "${Fmt.fixed(qualityOf(summary), 1)}%$DOT${t("$E.pr")} ${Fmt.js(rankOf(summary))}",
                lookups.about(summary),
                summary.optJSONArray("stat_names").strings().joinToString(DOT) { t(it) },
                Modifier.weight(1f).padding(vertical = Space.S2),
            )
            Pin("A", t("$E.pin_to_compare_a")) { model.pin(entry, 0) }
            Pin("B", t("$E.pin_to_compare_b")) { model.pin(entry, 1) }
            IconButton(Glyph.Close, t("common.delete")) { model.forget(entry) }
        }
    }
}

@Composable
private fun Pin(letter: String, name: String, onClick: () -> Unit) = BttButton(letter, onClick, Modifier.semantics { contentDescription = name })
