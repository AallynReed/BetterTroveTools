package net.aallyn.btt.gems

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import net.aallyn.btt.App
import net.aallyn.btt.Notices
import net.aallyn.btt.copyText
import net.aallyn.btt.readDocument
import net.aallyn.btt.t
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttDialog
import net.aallyn.btt.ui.ButtonKind
import net.aallyn.btt.ui.CheckRow
import net.aallyn.btt.ui.ConfirmDialog
import net.aallyn.btt.ui.FieldBox
import net.aallyn.btt.ui.Flow
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.GlyphIcon
import net.aallyn.btt.ui.Heading
import net.aallyn.btt.ui.IconButton
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.Line
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Select
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Surface
import net.aallyn.btt.ui.Type
import net.aallyn.btt.ui.surface
import net.aallyn.btt.writeDocument

private const val FILE_NAME = "star_chart_templates.json"

@Composable
fun StarScreen(model: StarModel) {
    LaunchedEffect(model) { model.open() }
    val chart = model.chart
    if (chart == null) {
        Column(Modifier.padding(Space.Surface), Arrangement.spacedBy(Space.S3)) {
            val failure = model.failure
            if (failure == null) {
                Text(t("gems.star_chart.calculating_constellations"), color = Ink.Muted)
            } else {
                Text(failure, color = Ink.DangerText)
                BttButton(t("common.retry"), model::open)
            }
        }
        return
    }
    val view = remember(chart) { StarView(chart) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        if (maxWidth >= 600.dp) {
            val panel = if (maxWidth >= 760.dp) 340.dp else 280.dp
            Row(Modifier.padding(horizontal = Space.Surface), Arrangement.spacedBy(Space.S4)) {
                ChartBox(model, chart, view, Modifier.weight(1f).fillMaxHeight().padding(bottom = Space.S3))
                Panel(model, chart, Modifier.width(panel).fillMaxHeight())
            }
        } else {
            Column(Modifier.padding(horizontal = Space.S2), Arrangement.spacedBy(Space.S2)) {
                ChartBox(model, chart, view, Modifier.weight(1f).fillMaxWidth())
                Panel(model, chart, Modifier.weight(1f).fillMaxWidth())
            }
        }
    }
}

@Composable
private fun ChartBox(model: StarModel, chart: StarChart, view: StarView, modifier: Modifier) = Column(modifier.surface()) {
    Row(Modifier.fillMaxWidth().padding(start = Space.Surface), verticalAlignment = Alignment.CenterVertically) {
        Text(
            "${t("common.nodes")}: ${model.selection.size}/${model.limit}",
            Modifier.weight(1f),
            color = if (model.selection.isEmpty()) Ink.Muted else LocalAccent.current,
            fontWeight = FontWeight.SemiBold,
        )
        IconButton(Glyph.ZoomIn, t("gems.star_chart.zoom_in"), Ink.Text) { view.zoomBy(1.5f) }
        IconButton(Glyph.ZoomOut, t("gems.star_chart.zoom_out"), Ink.Text, view.zoom > 1f) { view.zoomBy(1 / 1.5f) }
        IconButton(Glyph.Expand, t("gems.star_chart.reset_view"), Ink.Text) { view.reset() }
    }
    StarCanvas(model, chart, view, Modifier.fillMaxWidth().weight(1f))
}

@Composable
private fun Panel(model: StarModel, chart: StarChart, modifier: Modifier) {
    val list = rememberLazyListState()
    val focus = model.focus
    LaunchedEffect(focus) { if (focus != null) list.animateScrollToItem(0) }
    LazyColumn(modifier, list, PaddingValues(bottom = Space.S5), verticalArrangement = Arrangement.spacedBy(Space.S3)) {
        item(key = "star") { if (focus == null) Hint() else Details(model, chart.nodes[focus]) }
        item(key = "build") { CurrentBuild(model) }
        item(key = "find") { Find(model) }
        if (model.searching) items(model.found.toList(), key = { "found$it" }) { Found(model, chart.nodes[it]) }
    }
}

@Composable
private fun Hint() = Surface {
    listOf("native.gems.tap_a_star", "native.gems.hold_a_star", "native.gems.tap_the_center").forEach { Text("\u2022 ${t(it)}", color = Ink.Muted, style = Type.Label) }
}

@Composable
private fun Details(model: StarModel, node: StarNode) = Surface {
    val selected = node.index in model.selection
    Heading(if (selected) Glyph.CircleCheck else Glyph.Star, t(node.title)) { IconButton(Glyph.Close, t("common.close")) { model.focus = null } }
    Text(t("gems.star_chart.type_node", "type" to t(node.type)), color = Ink.Muted, style = Type.Label)
    if (node.description.isNotEmpty()) Text(t(node.description), color = Ink.Muted)
    node.stats.forEach { Line(t(it.name), "+${Fmt.js(it.value)}${if (it.percentage) "%" else ""}") }
    node.abilities.forEach { Text(t(it)) }
    node.obtainables.forEach { Text(t(it)) }
    Flow {
        if (node.kind == NodeKind.Root) {
            BttButton(t("native.gems.select_constellation"), { model.selectAll(node.constellation) }, glyph = Glyph.Check)
            BttButton(t("native.gems.deselect_constellation"), { model.deselect(node) }, glyph = Glyph.Close)
        } else {
            BttButton(t(if (selected) "native.gems.deselect_node" else "native.gems.select_node"), { model.tap(node) }, glyph = if (selected) Glyph.Close else Glyph.Plus)
        }
    }
}

private sealed interface Ask {
    data object Save : Ask
    data class Rename(val old: String) : Ask
    data class Delete(val name: String) : Ask
    data class Overwrite(val name: String, val old: String?) : Ask
}

@Composable
private fun CurrentBuild(model: StarModel) = Surface {
    val context = LocalContext.current
    var ask by remember { mutableStateOf<Ask?>(null) }
    Heading(Glyph.Star, t("gems.star_chart.current_build"))
    Row(verticalAlignment = Alignment.CenterVertically) {
        FieldBox(model.code, model::enterCode, Modifier.weight(1f), t("gems.star_chart.paste_build_code_here"), model.invalid)
        IconButton(Glyph.Copy, t("gems.star_chart.copy_build_code"), enabled = model.code.isNotEmpty()) { context.copyText(model.code, t("gems.star_chart.build_code_copied_to_clipboard")) }
    }
    if (model.invalid) Text(t("common.invalid_build_code"), color = Ink.DangerText, style = Type.Label)
    val pick = t("native.gems.templates")
    Select(pick, listOf("" to pick) + model.templates.map { it.first to it.first }, model.template, model::pickTemplate)
    Flow {
        BttButton(t("gems.star_chart.save_template"), { ask = Ask.Save }, kind = ButtonKind.Primary, enabled = !model.cheat && model.selection.isNotEmpty())
        if (model.template.isNotEmpty()) {
            IconButton(Glyph.Pen, t("gems.star_chart.rename_template"), Ink.Text) { ask = Ask.Rename(model.template) }
            IconButton(Glyph.Trash, t("gems.star_chart.delete_template"), Ink.DangerText) { ask = Ask.Delete(model.template) }
        }
    }
    if (model.cheat) Text(t("gems.star_chart.disable_cheat_mode_before_saving_templat_24905f"), color = Ink.Muted, style = Type.Label)
    TemplateFiles(model)
    CheckRow(t("gems.star_chart.cheat_mode"), model.cheat, { model.toggleCheat() }, hint = t("native.gems.cheat_mode_hint"))
    if (model.cheat) BttButton(t("native.gems.select_all_nodes"), { model.selectAll(null) }, glyph = Glyph.Check)

    val summary = model.summary
    if (model.selection.isEmpty() || summary == null) {
        Text(t("gems.star_chart.select_nodes_to_calculate_stats"), color = Ink.Muted)
    } else {
        Section(model, "stats", "gems.star_chart.aggregated_stats", summary.stats) { Line(t(it.name), "+${Fmt.js(it.value)}${if (it.percentage) "%" else ""}") }
        Section(model, "abilities", "gems.star_chart.active_abilities", summary.abilities) { Text(t(it)) }
        Section(model, "obtainables", "gems.star_chart.obtainables", summary.obtainables) { (name, count) -> Text(if (count > 1) "${count}x ${t(name)}" else t(name)) }
        BttButton(t("native.gems.clear_all_nodes"), model::clear, glyph = Glyph.Close)
    }

    fun save(name: String, old: String?) = if (old == null) model.saveTemplate(name) else model.renameTemplate(old, name)
    when (val now = ask) {
        null -> {}
        is Ask.Delete -> ConfirmDialog(t("gems.star_chart.delete_template"), t("gems.star_chart.are_you_sure_you_want_to_delete_name", "name" to now.name), t("common.delete"), { ask = null }) { model.deleteTemplate(now.name) }
        is Ask.Overwrite -> ConfirmDialog(t("gems.star_chart.overwrite_template"), t("gems.star_chart.a_template_named_name_already_exists_ove_0e5c9a", "name" to now.name), t("common.overwrite"), { ask = null }) { save(now.name, now.old) }
        Ask.Save, is Ask.Rename -> {
            val old = (now as? Ask.Rename)?.old
            NameDialog(old, { ask = null }) { name ->
                ask = null
                if (name == old) return@NameDialog
                if (model.templates.any { it.first == name }) ask = Ask.Overwrite(name, old) else save(name, old)
            }
        }
    }
}

@Composable
private fun NameDialog(old: String?, onClose: () -> Unit, onName: (String) -> Unit) {
    var name by rememberSaveable { mutableStateOf(old.orEmpty()) }
    BttDialog(
        t(if (old == null) "gems.star_chart.save_template" else "gems.star_chart.rename_template"),
        Glyph.Star,
        onClose,
        actions = {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(Space.S2, Alignment.End)) {
                BttButton(t("common.cancel"), onClose)
                BttButton(t("common.save"), { onName(name.trim()) }, kind = ButtonKind.Primary, enabled = name.isNotBlank())
            }
        },
    ) {
        Text(t(if (old == null) "gems.star_chart.enter_a_name_for_your_build" else "gems.star_chart.enter_a_new_name"), color = Ink.Muted)
        FieldBox(name, { name = it }, Modifier.fillMaxWidth(), t("gems.star_chart.template_name"))
    }
}

@Composable
private fun TemplateFiles(model: StarModel) {
    val context = LocalContext.current
    fun attempt(work: suspend () -> Unit) {
        App.scope.launch {
            try {
                work()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Notices.show(e.message ?: e.toString(), error = true)
            }
        }
    }
    val write = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        if (uri != null) attempt { Notices.show(t("native.gems.templates_saved_to_path", "path" to context.writeDocument(uri, model.templatesFile()))) }
    }
    val read = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) attempt { model.importTemplates(context.readDocument(uri)) }
    }
    Flow {
        BttButton(t("common.export"), { write.launch(FILE_NAME) }, glyph = Glyph.Download, enabled = model.templates.isNotEmpty())
        BttButton(t("gems.star_chart.import"), { read.launch(arrayOf("*/*")) }, glyph = Glyph.Import)
    }
}

@Composable
private fun <T> Section(model: StarModel, key: String, title: String, lines: List<T>, line: @Composable (T) -> Unit) {
    if (lines.isEmpty()) return
    val open = key !in model.folded
    Column {
        Row(Modifier.fillMaxWidth().clickable(role = Role.Button) { model.fold(key) }.heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(t(title), Modifier.weight(1f), fontWeight = FontWeight.SemiBold)
            GlyphIcon(if (open) Glyph.ChevronDown else Glyph.ChevronRight, 14.dp, Ink.Muted)
        }
        if (open) Column(verticalArrangement = Arrangement.spacedBy(Space.S1)) { lines.forEach { line(it) } }
    }
}

@Composable
private fun Find(model: StarModel) = Surface {
    Row(verticalAlignment = Alignment.CenterVertically) {
        FieldBox(model.search, { model.search = it }, Modifier.weight(1f), t("gems.star_chart.search_nodes_abilities"))
        IconButton(Glyph.Close, t("gems.star_chart.clear_search"), enabled = model.search.isNotEmpty()) { model.search = "" }
    }
    val highlight = t("native.gems.highlight_stat")
    Row(verticalAlignment = Alignment.CenterVertically) {
        Select(highlight, listOf("" to highlight) + model.stats, model.stat, { model.stat = it }, Modifier.weight(1f))
        IconButton(Glyph.Close, t("gems.star_chart.clear_stat_highlight"), enabled = model.stat.isNotEmpty()) { model.stat = "" }
    }
    if (model.stat.isNotEmpty()) Text("${t("gems.star_chart.highlighted_nodes")}: ${model.withStat.size}", color = Ink.Muted, style = Type.Label)
    if (model.searching) Text("${t("gems.star_chart.matches")}: ${model.found.size}", color = Ink.Muted, style = Type.Label)
}

/** A search match. Tapping it shows the star without selecting it. */
@Composable
private fun Found(model: StarModel, node: StarNode) = Row(
    Modifier.fillMaxWidth().surface().clickable(role = Role.Button) { model.focus = node.index }.heightIn(min = 48.dp).padding(horizontal = Space.Surface, vertical = Space.S2),
    Arrangement.spacedBy(Space.S2),
    Alignment.CenterVertically,
) {
    val selected = node.index in model.selection
    GlyphIcon(if (selected) Glyph.CircleCheck else Glyph.Star, 16.dp, if (selected) LocalAccent.current else Ink.Muted)
    Column {
        Text(t(node.title))
        val stats = node.stats.joinToString(" \u00b7 ") { "${t(it.name)} +${Fmt.js(it.value)}${if (it.percentage) "%" else ""}" }
        if (stats.isNotEmpty()) Text(stats, color = Ink.Muted, style = Type.Label)
    }
}
