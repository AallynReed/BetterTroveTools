package net.aallyn.btt.calculators

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import net.aallyn.btt.Core
import net.aallyn.btt.Notices
import net.aallyn.btt.Settings
import org.json.JSONArray
import org.json.JSONObject

/** One calculator row, as core's `get_calculators` describes it. */
data class StatRow(
    val name: String,
    val badge: String,
    val percent: Boolean,
    val switch: Boolean,
    val on: Boolean,
    val multiplier: Boolean,
    val num: Double,
    val min: Double,
    val max: Double,
    val numberMax: Double,
    val step: Double,
)

enum class StatList(val key: String, val saved: String) {
    PowerRank("power_rank", "prValues"),
    MagicFind("magic_find", "mfValues"),
    Light("light", "lightValues"),
}

data class Results(
    val totals: JSONObject,
    val rows: Map<StatList, List<StatRow>>,
    val trove: Double,
    val geode: Double,
    val lilypad: Boolean,
)

sealed interface Star {
    data object Empty : Star
    data object Parsing : Star
    data object Invalid : Star
    data class Parsed(val nodes: Int) : Star
}

/**
 * The calculators' inputs. Core owns the formulas and the saved shape; an edit shows at once and
 * the totals follow when core answers.
 */
class CalculatorsModel(private val scope: CoroutineScope) {
    var results by mutableStateOf<Results?>(null)
        private set
    var failure by mutableStateOf<String?>(null)
        private set
    var tab by mutableStateOf("pr-tab")
        private set
    var code by mutableStateOf("")
        private set
    var template by mutableStateOf("")
        private set
    var templates by mutableStateOf<List<Pair<String, String>>>(emptyList())
        private set
    var star by mutableStateOf<Star>(Star.Empty)
        private set

    private var state: JSONObject? = (Settings.pref(STATE_KEY) as? JSONObject)?.let { JSONObject(it.toString()) }
    private var starStats: JSONObject? = null
    private var revision = 0
    private var edited = false
    private var parses = 0
    private val work = Channel<Unit>(Channel.CONFLATED)

    init {
        scope.launch { for (ignored in work) compute() }
        work.trySend(Unit)
        code = state?.optString("starChartCode").orEmpty()
        parse()
    }

    fun selectTab(key: String) {
        tab = key
        edit { put("activeTab", key) }
    }

    fun setSwitch(list: StatList, name: String, on: Boolean) = setValue(list, name, on) { it.copy(on = on) }

    fun setNumber(list: StatList, name: String, value: Double) = setValue(list, name, value) { it.copy(num = value) }

    fun setTrove(value: Double) {
        results = results?.copy(trove = value)
        edit { put("troveMastery", value) }
    }

    fun setGeode(value: Double) {
        results = results?.copy(geode = value)
        edit { put("geodeMastery", value) }
    }

    fun setLilypad(on: Boolean) {
        results = results?.copy(lilypad = on)
        edit { put("lilypad", on) }
    }

    /** Core fills anything missing from the saved shape with its default. */
    fun reset(tab: String) = edit {
        when (tab) {
            "pr-tab" -> remove("prValues")
            "light-tab" -> remove("lightValues")
            "mastery-tab" -> {
                remove("troveMastery")
                remove("geodeMastery")
            }
            "mf-tab" -> {
                remove("mfValues")
                pickCode("", "")
            }
        }
    }

    fun enterCode(text: String) {
        val trimmed = text.trim()
        pickCode(trimmed, templates.firstOrNull { trimmed.isNotEmpty() && it.second == trimmed }?.first.orEmpty())
    }

    fun pickTemplate(name: String) = pickCode(templates.firstOrNull { it.first == name }?.second ?: code, name)

    fun refreshTemplates() {
        scope.launch {
            try {
                val saved = Core.request("get_star_chart_templates")
                templates = saved.keys().asSequence().map { it to saved.getString(it) }.toList()
                template = templates.firstOrNull { code.isNotEmpty() && it.second == code }?.first.orEmpty()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Notices.show(e.message ?: e.toString(), error = true)
            }
        }
    }

    private fun setValue(list: StatList, name: String, value: Any, change: (StatRow) -> StatRow) {
        results = results?.let { r -> r.copy(rows = r.rows + (list to r.rows.getValue(list).map { if (it.name == name) change(it) else it })) }
        edit { (optJSONObject(list.saved) ?: JSONObject().also { put(list.saved, it) }).put(name, value) }
    }

    private fun pickCode(newCode: String, name: String) {
        val changed = newCode != code
        code = newCode
        template = name
        edit {
            put("starChartCode", newCode)
            put("starChartTemplate", name)
        }
        if (changed) parse()
    }

    private fun parse() {
        val seq = ++parses
        val current = code
        starStats = null
        star = if (current.isEmpty()) Star.Empty else Star.Parsing
        work.trySend(Unit)
        if (current.isEmpty()) return
        scope.launch {
            val parsed = try {
                Core.request("parse_star_chart_code", current)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (seq == parses) star = Star.Invalid
                Notices.show(e.message ?: e.toString(), error = true)
                return@launch
            }
            if (seq != parses) return@launch
            val nodes = parsed.optInt("paths_count")
            star = if (nodes > 0) Star.Parsed(nodes) else Star.Invalid
            starStats = if (nodes > 0) parsed.optJSONObject("stats") else null
            work.trySend(Unit)
        }
    }

    private inline fun edit(change: JSONObject.() -> Unit) {
        val target = state ?: JSONObject().also { state = it }
        target.change()
        revision++
        edited = true
        work.trySend(Unit)
    }

    private suspend fun compute() {
        val asked = revision
        val sent = state?.let { JSONObject(it.toString()) }
        try {
            val data = Core.request("get_calculators", sent, starStats)
            val fresh = read(data)
            if (asked != revision) {
                results = results?.copy(totals = data) ?: fresh
                return
            }
            state = data.getJSONObject("state")
            tab = data.getJSONObject("state").getString("activeTab")
            results = fresh
            failure = null
            if (edited) {
                edited = false
                Settings.setPref(STATE_KEY, JSONObject(data.getJSONObject("state").toString()))
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            failure = e.message ?: e.toString()
        }
    }

    private fun read(data: JSONObject): Results {
        val state = data.getJSONObject("state")
        return Results(
            totals = data,
            rows = StatList.entries.associateWith { rows(data.getJSONObject(it.key).getJSONArray("rows")) },
            trove = state.getDouble("troveMastery"),
            geode = state.getDouble("geodeMastery"),
            lilypad = state.getBoolean("lilypad"),
        )
    }

    private fun rows(array: JSONArray) = List(array.length()) { i ->
        val row = array.getJSONObject(i)
        val switch = row.getBoolean("switch")
        fun number(key: String) = if (switch) 0.0 else row.getDouble(key)
        StatRow(
            name = row.getString("name"),
            badge = row.getString("badge"),
            percent = row.getBoolean("percent"),
            switch = switch,
            on = switch && row.getBoolean("on"),
            multiplier = switch && row.getBoolean("multiplier"),
            num = number("num"),
            min = number("min"),
            max = number("max"),
            numberMax = number("number_max"),
            step = number("step"),
        )
    }

    private companion object {
        const val STATE_KEY = "state_calculators"
    }
}
