package net.aallyn.btt.gems

import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.aallyn.btt.Core
import net.aallyn.btt.Notices
import net.aallyn.btt.Settings
import net.aallyn.btt.t
import org.json.JSONException
import org.json.JSONObject

class StarModel(private val scope: CoroutineScope) {
    var chart by mutableStateOf<StarChart?>(null)
        private set
    var failure by mutableStateOf<String?>(null)
        private set
    var selection by mutableStateOf<Set<Int>>(emptySet())
        private set
    var code by mutableStateOf("")
        private set
    var cheat by mutableStateOf(false)
        private set
    var folded by mutableStateOf<Set<String>>(emptySet())
        private set
    var templates by mutableStateOf<List<Pair<String, String>>>(emptyList())
        private set

    /** The star whose details are shown. */
    var focus by mutableStateOf<Int?>(null)
    var search by mutableStateOf("")
    var stat by mutableStateOf("")

    val limit get() = if (cheat) 120 else 40

    val template by derivedStateOf {
        val chart = chart
        if (chart == null || code.isBlank()) "" else chart.normalize(code).let { current -> templates.firstOrNull { chart.normalize(it.second) == current }?.first.orEmpty() }
    }
    val invalid by derivedStateOf { code.isNotBlank() && chart?.decode(code)?.isEmpty() == true }
    val summary by derivedStateOf { chart?.summary(selection) }
    val replaced by derivedStateOf { chart?.overwritten(selection).orEmpty() }
    val tips by derivedStateOf { chart?.tips(selection).orEmpty() }
    val curves by derivedStateOf { chart?.curves(selection).orEmpty() }

    /** Every stat name with its translation, in the user's language's order. */
    val stats by derivedStateOf { chart?.nodes.orEmpty().flatMap { node -> node.stats.map { it.name.trim() } }.filter { it.isNotEmpty() }.distinct().map { it to t(it) }.sortedBy { it.second } }
    val withStat by derivedStateOf { if (stat.isEmpty()) emptySet() else stars { node -> node.stats.any { it.name.trim() == stat } } }
    val searching get() = search.trim().length >= 2
    val found by derivedStateOf {
        val query = search.trim().lowercase()
        if (!searching) emptySet() else stars { node ->
            (listOf(node.title, node.description) + node.abilities + node.obtainables + node.stats.map { it.name }).any { it.isNotEmpty() && (query in t(it).lowercase() || query in it.lowercase()) }
        }
    }

    private var opening = false

    init {
        (Settings.pref(STATE_KEY) as? JSONObject)?.let { saved ->
            code = saved.text("buildCode")
            cheat = saved.optBoolean("cheatModeEnabled")
            saved.optJSONObject("summarySections")?.let { open -> folded = SECTIONS.filterNot { open.optBoolean(it, true) }.toSet() }
        }
    }

    fun open() {
        if (opening) return
        opening = true
        scope.launch {
            try {
                if (chart == null) {
                    failure = null
                    chart = withContext(Dispatchers.Default) {
                        val reply = Core.reply("get_calculated_star_chart")
                        val origin = reply.getJSONArray("origin")
                        StarChart(reply.getJSONObject("data"), origin.getDouble(0), origin.getDouble(1))
                    }.also { loaded -> loaded.load(code, limit)?.let { selection = it.first } }
                }
                templates = starChartTemplates()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (chart == null) failure = t("gems.star_chart.error_loading_chart_data_error", "error" to (e.message ?: e.toString()))
                else problem(e.message ?: e.toString())
            } finally {
                opening = false
            }
        }
    }

    fun tap(node: StarNode) {
        val chart = chart ?: return
        focus = node.index
        if (node.kind == NodeKind.Root) return select(chart.deselect(node.index, selection))
        val (next, click) = chart.click(node.index, selection, limit)
        if (click == Click.Limit) overLimit() else select(next)
    }

    fun clear() {
        if (selection.isEmpty()) return
        select(emptySet())
        Notices.show(t("gems.star_chart.all_active_nodes_cleared"))
    }

    /** One constellation, or every star. */
    fun selectAll(constellation: Int?) {
        val (next, more) = chart?.selectAll(constellation, selection, limit) ?: return
        select(next)
        if (more) overLimit()
    }

    fun deselect(node: StarNode) = chart?.let { select(it.deselect(node.index, selection)) }

    fun enterCode(text: String) {
        code = text.trim()
        chart?.load(code, limit)?.let { selection = it.first }
        persist()
    }

    fun toggleCheat() {
        if (cheat && selection.size > 40) return problem(t("gems.star_chart.reduce_active_nodes_to_40_or_fewer_befor_db38a4"))
        cheat = !cheat
        persist()
        Notices.show(t(if (cheat) "gems.star_chart.cheat_mode_enabled_node_limit_set_to_120" else "gems.star_chart.cheat_mode_disabled_node_limit_set_to_40"))
    }

    fun fold(section: String) {
        folded = if (section in folded) folded - section else folded + section
        persist()
    }

    fun pickTemplate(name: String) {
        val saved = templates.firstOrNull { it.first == name } ?: return
        val (next, skipped) = chart?.load(saved.second, limit) ?: return problem(t("gems.star_chart.no_valid_nodes_found_in_build_code"))
        select(next)
        val loaded = "loaded" to next.size.toString()
        if (skipped > 0) problem(t("gems.star_chart.loaded_loaded_nodes_skipped_skipped_max_f84184", loaded, "skipped" to skipped.toString(), "limit" to limit.toString()))
        else Notices.show(t("gems.star_chart.successfully_loaded_loaded_nodes", loaded))
    }

    fun saveTemplate(name: String) = change("gems.star_chart.error_saving_template") {
        Core.done("save_star_chart_template", name, code)
        t("gems.star_chart.template_name_saved", "name" to name)
    }

    fun renameTemplate(old: String, name: String) {
        val saved = templates.firstOrNull { it.first == old } ?: return
        change("gems.star_chart.error_renaming_template") {
            Core.done("save_star_chart_template", name, saved.second)
            Core.done("delete_star_chart_template", old)
            t("gems.star_chart.template_renamed_to_name", "name" to name)
        }
    }

    fun deleteTemplate(name: String) = change("gems.star_chart.error_deleting_template") {
        Core.done("delete_star_chart_template", name)
        t("gems.star_chart.template_name_deleted", "name" to name)
    }

    fun templatesFile(): String = JSONObject().apply { templates.forEach { (name, code) -> put(name, code) } }.toString(2)

    fun importTemplates(text: String) {
        val file = try {
            JSONObject(text.removePrefix("\uFEFF"))
        } catch (e: JSONException) {
            return problem(t("gems.star_chart.invalid_templates_file"))
        }
        val entries = file.keys().asSequence().filter { it.isNotEmpty() && file.get(it) is String }.toList()
        if (entries.isEmpty()) return problem(t("gems.star_chart.no_valid_templates_in_file"))
        change("gems.star_chart.error_saving_template") {
            entries.forEach { Core.done("save_star_chart_template", it, file.getString(it)) }
            t("gems.star_chart.imported_count_templates", "count" to entries.size.toString())
        }
    }

    private fun stars(match: (StarNode) -> Boolean): Set<Int> = chart?.nodes.orEmpty().filter { it.kind != NodeKind.Root && match(it) }.mapTo(LinkedHashSet()) { it.index }

    private fun select(next: Set<Int>) {
        selection = next
        code = chart?.encode(next).orEmpty()
        persist()
    }

    private fun overLimit() = problem(t("gems.star_chart.cannot_exceed_maximum_of_limit_active_no_a1d299", "limit" to limit.toString()))

    private fun problem(text: String) = Notices.show(text, error = true)

    private fun persist() = Settings.setPref(
        STATE_KEY,
        JSONObject().put("buildCode", code).put("cheatModeEnabled", cheat)
            .put("summarySections", JSONObject().apply { SECTIONS.forEach { put(it, it !in folded) } }),
    )

    private fun change(failed: String, work: suspend () -> String) {
        scope.launch {
            try {
                val done = work()
                Notices.show(done)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                android.util.Log.w("btt", "templates: ${e.message}")
                problem(t(failed))
            }
            open()
        }
    }

    companion object {
        private const val STATE_KEY = "state_star_chart"
        val SECTIONS = listOf("stats", "abilities", "obtainables")
    }
}
