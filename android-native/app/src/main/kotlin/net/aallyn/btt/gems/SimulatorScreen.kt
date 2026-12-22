package net.aallyn.btt.gems

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import net.aallyn.btt.t
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttDialog
import net.aallyn.btt.ui.BttSlider
import net.aallyn.btt.ui.ButtonKind
import net.aallyn.btt.ui.CheckRow
import net.aallyn.btt.ui.ConfirmDialog
import net.aallyn.btt.ui.Flow
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.Heading
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.Labelled
import net.aallyn.btt.ui.Line
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Picture
import net.aallyn.btt.ui.Radius
import net.aallyn.btt.ui.Select
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Surface
import net.aallyn.btt.ui.Type
import net.aallyn.btt.ui.Well
import net.aallyn.btt.ui.surface
import net.aallyn.btt.ui.well
import org.json.JSONObject

private const val S = "gems.gem_simulator"
private val SLOT = 50.dp
private val shape = RoundedCornerShape(Radius.Control)

/** Element hues from the game, used only to tell the rows apart. */
private val HUES = mapOf("Fire" to Color(0xFFE57373), "Water" to Color(0xFF64B5F6), "Air" to Color(0xFFFFF59D), "Cosmic" to Color(0xFF4DB6AC))

private fun gemName(gem: JSONObject) = gem.text("gem_name").let { if (it.isEmpty()) "(${t("$S.unnamed_gem")})" else t(it) }

private fun rank(gem: JSONObject) = Fmt.js(gem.optDouble("power_rank", 0.0))

private fun percent(value: Double, digits: Int = 1) = "${Fmt.fixed(value * 100, digits)}%"

@Composable
fun SimulatorScreen(model: SimulatorModel) {
    LaunchedEffect(model) { model.open() }
    val lookups = model.lookups
    val storage = model.storage
    if (lookups == null || storage == null) {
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
    var trashing by remember { mutableStateOf(false) }
    BackHandler(model.move != null, model::cancelMove)
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth >= 760.dp
        Column(Modifier.padding(horizontal = if (maxWidth < 600.dp) Space.S2 else Space.Surface)) {
            if (model.move != null) MoveBar(model) { trashing = true }
            if (wide) {
                Row(horizontalArrangement = Arrangement.spacedBy(Space.S4)) {
                    Page(Modifier.weight(0.5f)) {
                        item { Equipped(model, storage, lookups) }
                        item { Inventory(model, storage) }
                    }
                    Page(Modifier.weight(0.5f)) {
                        item { Forge(model, lookups) }
                        item {
                            Surface {
                                val gem = storage.selected
                                if (gem == null) {
                                    Text(t("$S.select_a_gem_to_view_details"), color = Ink.Muted)
                                } else {
                                    Heading(Glyph.Gem, gemName(gem))
                                    Details(model, lookups, gem)
                                    Actions(model, storage, gem) { trashing = true }
                                }
                            }
                        }
                    }
                }
            } else {
                Page(Modifier) {
                    item { Forge(model, lookups) }
                    val loose = storage.selected?.takeIf { !storage.stored }
                    if (loose != null) item { Loose(loose) { model.showing = true } }
                    item { Equipped(model, storage, lookups) }
                    item { Inventory(model, storage) }
                }
            }
        }
        val gem = storage.selected
        if (!wide && model.showing && gem != null) {
            BttDialog(gemName(gem), Glyph.Gem, { model.showing = false }, 860.dp, { Actions(model, storage, gem) { trashing = true } }) {
                Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(Space.S2)) { Details(model, lookups, gem) }
            }
        }
    }
    if (trashing) {
        val text = if (model.move != null) "$S.are_you_sure_you_want_to_permanently_del_c3cfbb" else "$S.are_you_sure_you_want_to_permanently_del_5d2ff5"
        ConfirmDialog(t("$S.trash_gem"), t(text), t("common.delete"), { trashing = false }, onConfirm = model::trash)
    }
}

@Composable
private fun Page(modifier: Modifier, content: LazyListScope.() -> Unit) =
    LazyColumn(modifier, contentPadding = PaddingValues(bottom = Space.S5), verticalArrangement = Arrangement.spacedBy(Space.S3), content = content)

@Composable
private fun MoveBar(model: SimulatorModel, onTrash: () -> Unit) = Column(Modifier.padding(bottom = Space.S2)) {
    Column(Modifier.fillMaxWidth().surface(LocalAccent.current).padding(Space.S3), Arrangement.spacedBy(Space.S1)) {
        Text(t("native.gems.tap_a_slot"))
        Flow {
            BttButton(t("common.cancel"), model::cancelMove)
            BttButton(t("$S.trash"), onTrash, glyph = Glyph.Trash, kind = ButtonKind.Danger)
        }
    }
}

/** A gem that is in no slot yet. */
@Composable
private fun Loose(gem: JSONObject, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().surface(Ink.Warning.copy(alpha = 0.5f)).clickable(role = Role.Button, onClick = onClick).padding(Space.S3),
    Arrangement.spacedBy(Space.S3),
    Alignment.CenterVertically,
) {
    Face(gem, SLOT)
    Column {
        Text(gemName(gem), fontWeight = FontWeight.Bold)
        Text(t("native.gems.not_in_inventory"), color = Ink.Warning, style = Type.Label)
    }
}

@Composable
private fun Face(gem: JSONObject, size: Dp) = Box(Modifier.size(size)) {
    val small = if (size > SLOT) 13.sp else 10.sp
    @Composable
    fun mark(text: String, at: Alignment) = Text(
        text,
        Modifier.align(at).padding(1.dp).background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(4.dp)).padding(horizontal = 3.dp),
        fontSize = small,
        lineHeight = small,
        fontWeight = FontWeight.Bold,
        maxLines = 1,
        softWrap = false,
    )
    Picture("gems/gem_tiers/${gem.getInt("tier")}.png", size)
    Picture("gems/gem_types/${gem.getInt("type")}/elements/${gem.getInt("element")}.png", size * 0.8f, Modifier.align(Alignment.Center))
    mark("Lv.${gem.getInt("level")}", Alignment.TopStart)
    mark(rank(gem), Alignment.BottomEnd)
}

@Composable
private fun Slot(model: SimulatorModel, storage: GemStorage, spot: Spot, empty: String, placeholder: String? = null) {
    val gem = storage.at(spot)
    val move = model.move
    val moved = move?.let { if (it.from != null) storage.at(it.from) else storage.selected }
    val edge = when {
        move != null && move.from == spot -> Ink.Warning
        moved != null && spot.pane == Pane.Equipped && storage.fits(moved, spot.index) -> Ink.Success
        storage.source == spot -> LocalAccent.current
        else -> Ink.Hairline
    }
    val name = if (gem == null) empty else "${gemName(gem)}, ${t("common.level")} ${gem.getInt("level")}, ${t("common.power_rank")} ${rank(gem)}"
    Box(
        Modifier.size(SLOT).clip(shape).background(Ink.Page).border(if (edge == Ink.Hairline) 1.dp else 2.dp, edge, shape)
            .clickable(gem != null || move != null, role = Role.Button) { model.tap(spot) }
            .semantics { contentDescription = name },
        Alignment.Center,
    ) {
        if (gem != null) Face(gem, SLOT - 4.dp) else if (placeholder != null) Picture(placeholder, SLOT * 0.6f, faded = true)
    }
}

@Composable
private fun Equipped(model: SimulatorModel, storage: GemStorage, lookups: Lookups) = Surface {
    Heading(Glyph.User, t("$S.equipped_gems_stats").replace("&amp;", "&"))
    Flow {
        lookups.elements.forEachIndexed { row, (element, name) ->
            val hue = HUES[name] ?: Ink.Muted
            Column(Modifier.width(SLOT * 3 + 20.dp).border(1.dp, hue.copy(alpha = 0.6f), shape).padding(horizontal = 6.dp).padding(bottom = 6.dp)) {
                CheckRow(t(name), storage.buffed(element), { model.toggle(element, it) })
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    repeat(3) { i ->
                        val type = GemStorage.typeAt(i)
                        Slot(model, storage, Spot(Pane.Equipped, row * 3 + i), "${t(name)} ${t(lookups.types.named(type).orEmpty())}", "gems/gem_types/$type/elements/$element.png")
                    }
                }
            }
        }
    }
    val (rank, stats) = remember(storage) { storage.totals() }
    Well {
        Text(t("$S.total_power_rank_pr", "pr" to Fmt.js(rank)), color = LocalAccent.current, style = Type.Heading, fontWeight = FontWeight.Bold)
        if (stats.isNotEmpty()) HorizontalDivider(color = Ink.Hairline)
        stats.forEach { (name, value) -> Line(t(name), Fmt.stat(value)) }
    }
}

@Composable
private fun Inventory(model: SimulatorModel, storage: GemStorage) = Surface {
    Heading(Glyph.Cubes, t("$S.inventory"))
    val empty = t("native.gems.empty_slot")
    Flow { storage.inventory.indices.forEach { Slot(model, storage, Spot(Pane.Inventory, it), empty) } }
    BttButton(if (model.busy == Busy.Syncing) "\u2026" else t("$S.sync_inventory_bases"), model::sync, enabled = model.busy == null)
}

@Composable
private fun Forge(model: SimulatorModel, lookups: Lookups) = Surface {
    val recipe = model.recipe
    val none = "(${t("common.none")})"
    @Composable
    fun choice(name: String, table: List<Pair<Int, String>>, held: Int?, modifier: Modifier, onPick: (Int?) -> Unit) = Labelled(name, modifier) {
        Select(name, listOf("" to none) + table.map { (id, caption) -> id.toString() to t(caption) }, held?.toString().orEmpty(), { onPick(it.toIntOrNull()) })
    }
    Heading(Glyph.Burst, t("$S.gem_forge"))
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S2)) {
        choice(t("common.type"), lookups.types, recipe.type, Modifier.weight(1f)) { model.recipe = recipe.copy(type = it) }
        choice(t("common.tier"), lookups.tiers, recipe.tier, Modifier.weight(1f)) { model.recipe = recipe.copy(tier = it) }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S2)) {
        choice(t("common.element"), lookups.elements, recipe.element, Modifier.weight(1f)) { model.recipe = recipe.copy(element = it) }
        if (recipe.type == 1) choice(t("common.restriction"), lookups.restrictions, recipe.restriction, Modifier.weight(1f)) { model.recipe = recipe.copy(restriction = it) }
    }
    Labelled(t("common.level"), value = recipe.level.toString()) {
        BttSlider(t("common.level"), recipe.level.toDouble(), 1.0, 35.0, 1.0, { model.recipe = recipe.copy(level = it.toInt()) })
    }
    CheckRow(t("$S.random_augment"), recipe.random, { model.recipe = recipe.copy(random = it) })
    if (!recipe.random) {
        Labelled(t("$S.augment"), hint = t("$S.how_far_the_generated_gem_s_stats_are_al_ed1cc0"), value = recipe.augment.toString()) {
            BttSlider(t("$S.augment"), recipe.augment.toDouble(), 0.0, 100.0, 1.0, { model.recipe = recipe.copy(augment = it.toInt()) })
        }
    }
    BttButton(if (model.busy == Busy.Forging) "\u2026" else t("$S.generate_random_gem"), model::forge, Modifier.fillMaxWidth(), kind = ButtonKind.Primary, enabled = model.busy == null)
}

@Composable
private fun Details(model: SimulatorModel, lookups: Lookups, gem: JSONObject) {
    val facts = @Composable {
        Well {
            fun named(table: List<Pair<Int, String>>, key: String) = t(table.named(gem.getInt(key)).orEmpty())
            Line(t("$S.power_rank"), rank(gem))
            Line(t("$S.level"), gem.getInt("level").toString())
            Line(t("$S.type"), named(lookups.types, "type"))
            Line(t("$S.tier"), named(lookups.tiers, "tier"))
            Line(t("$S.quality"), percent(gem.optDouble("quality", 0.0)))
        }
    }
    BoxWithConstraints {
        if (maxWidth < 300.dp * LocalDensity.current.fontScale) {
            Column(verticalArrangement = Arrangement.spacedBy(Space.S2), horizontalAlignment = Alignment.CenterHorizontally) {
                Face(gem, 88.dp)
                facts()
            }
        } else {
            Row(horizontalArrangement = Arrangement.spacedBy(Space.S3), verticalAlignment = Alignment.CenterVertically) {
                Face(gem, 88.dp)
                facts()
            }
        }
    }
    gem.getJSONArray("stats").objects().forEachIndexed { i, stat -> StatRow(gem, stat, i, model.stat == i) { model.stat = i } }
    Flow {
        lookups.augments.forEach { (id, name) -> Tool("gems/augments/$id.png", t(name), model.upgrade == Upgrade.Augment(id)) { model.upgrade = Upgrade.Augment(id) } }
        Tool("gems/modifiers/spark.png", t("native.gems.change_stat"), model.upgrade == Upgrade.Spark) { model.upgrade = Upgrade.Spark }
        Tool("gems/modifiers/flare.png", t("native.gems.move_boost"), model.upgrade == Upgrade.Flare) { model.upgrade = Upgrade.Flare }
    }
}

@Composable
private fun Actions(model: SimulatorModel, storage: GemStorage, gem: JSONObject, onTrash: () -> Unit) {
    val refused = model.refused
    if (refused != null) Text(refused, color = Ink.DangerText)
    Flow {
        val max = gem.optBoolean("is_max_level")
        BttButton(if (model.busy == Busy.Leveling) "\u2026" else t(if (max) "$S.max_level" else "$S.level_up"), model::levelUp, enabled = !max && model.busy == null)
        val action = when (model.upgrade) {
            null -> "native.gems.action"
            is Upgrade.Augment -> "native.gems.augment_stat"
            Upgrade.Spark -> "native.gems.change_stat"
            Upgrade.Flare -> "native.gems.move_boost"
        }
        BttButton(if (model.busy == Busy.Upgrading) "\u2026" else t(action), model::applyUpgrade, enabled = model.upgrade != null && model.busy == null)
    }
    Flow {
        if (!storage.stored) BttButton(t("$S.add_to_inventory"), model::store, glyph = Glyph.Plus, kind = ButtonKind.Primary)
        BttButton(t("native.gems.move_gem"), model::startMove, glyph = Glyph.Sliders)
        BttButton(t("$S.trash"), onTrash, glyph = Glyph.Trash, kind = ButtonKind.Danger)
    }
}

@Composable
private fun StatRow(gem: JSONObject, stat: JSONObject, index: Int, on: Boolean, onPick: () -> Unit) {
    val (name, value) = gem.statAt(index)
    Column(
        Modifier.fillMaxWidth().well(if (on) LocalAccent.current else Ink.Hairline).selectable(on, role = Role.RadioButton, onClick = onPick).padding(Space.S2),
        Arrangement.spacedBy(Space.S2),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(Space.S2)) {
            Text(Fmt.fixed(value ?: 0.0, 2), fontWeight = FontWeight.Bold)
            Text(t(name), Modifier.weight(1f), color = Ink.Muted)
            Text(percent(stat.optDouble("augmentation_progress", 0.0)))
        }
        Row(horizontalArrangement = Arrangement.spacedBy(Space.S2)) {
            stat.getJSONArray("containers").objects().forEach { box ->
                val fill = box.getDouble("value")
                Column(Modifier.width(56.dp), Arrangement.spacedBy(2.dp)) {
                    Text(percent(box.getDouble("real_value"), 0), style = Type.Label)
                    val bar = RoundedCornerShape(2.dp)
                    Box(Modifier.fillMaxWidth().height(4.dp).clip(bar).background(Ink.Raised)) {
                        val color = if (fill < 0.33) Ink.Danger else if (fill < 0.66) Ink.Warning else Ink.Success
                        Box(Modifier.fillMaxWidth(fill.coerceIn(0.0, 1.0).toFloat()).height(4.dp).background(color, bar))
                    }
                }
            }
        }
    }
}

@Composable
private fun Tool(picture: String, name: String, on: Boolean, onPick: () -> Unit) {
    val accent = LocalAccent.current
    Box(
        Modifier.size(48.dp).clip(shape).background(if (on) accent.copy(alpha = 0.16f) else Ink.Page).border(1.dp, if (on) accent else Ink.Hairline, shape)
            .selectable(on, role = Role.RadioButton, onClick = onPick).semantics { contentDescription = name },
        Alignment.Center,
    ) { Picture(picture, 32.dp) }
}
