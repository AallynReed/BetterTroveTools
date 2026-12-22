package net.aallyn.btt.gems

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import net.aallyn.btt.Core
import net.aallyn.btt.CoreException
import net.aallyn.btt.Notices
import net.aallyn.btt.Settings
import net.aallyn.btt.reason
import net.aallyn.btt.t
import org.json.JSONArray
import org.json.JSONObject

/** A stat row as typed. A blank value is not the same as 0. */
data class StatEntry(val kind: Int? = null, val value: String = "", val extra: Int = 0) {
    val valued get() = value.isNotBlank() && Fmt.number(value) >= 0
}

data class GemEntry(val type: Int = 1, val tier: Int = 4, val level: String = "1", val stats: List<StatEntry> = List(3) { StatEntry() }) {
    val levelNumber get() = Fmt.number(level).takeIf { level.isNotBlank() && it.isFinite() }?.toInt()?.coerceIn(1, 35) ?: 1
    val valued get() = stats.all { it.valued }
    val complete get() = stats.all { it.valued && it.kind != null }

    /** Keeps the extra containers within what this level has given out. */
    fun bounded(): GemEntry {
        var left = levelNumber.coerceAtMost(15) / 5
        return copy(stats = stats.map { stat -> stat.copy(extra = stat.extra.coerceIn(0, 3).coerceAtMost(left)).also { left -= it.extra } })
    }

    fun spread(extras: JSONArray?): GemEntry =
        if (extras == null || extras.length() != stats.size) this else copy(stats = stats.mapIndexed { i, stat -> stat.copy(extra = extras.getInt(i)) })

    fun payload(): JSONObject = JSONObject().put("type", type).put("tier", tier).put("level", levelNumber)
        .put("stats", JSONArray(stats.map { JSONObject().put("type", it.kind ?: 0).put("value", Fmt.number(it.value)).put("extra_containers", it.extra) }))
}

/** An evaluated gem and the inputs it came from. */
class FullResult(val payload: JSONObject, val data: JSONObject)

class EvaluatorModel(private val scope: CoroutineScope) {
    var lookups by mutableStateOf<Lookups?>(null)
        private set
    var failure by mutableStateOf<String?>(null)
        private set
    var full by mutableStateOf((Settings.pref(STATE_KEY) as? JSONObject)?.text("activeMode") == "full")
        private set
    var simpleGem by mutableStateOf(GemEntry())
    var powerRank by mutableStateOf("")
    var gem by mutableStateOf(GemEntry())
        private set
    var simpleResult by mutableStateOf<JSONObject?>(null)
        private set
    var fullResult by mutableStateOf<FullResult?>(null)
        private set
    var next by mutableStateOf<JSONObject?>(null)
        private set
    var ranges by mutableStateOf<List<Pair<Double, Double>?>>(listOf(null, null, null))
        private set
    var evaluating by mutableStateOf(false)
        private set
    var guessing by mutableStateOf(false)
        private set
    var history by mutableStateOf((Settings.pref(HISTORY_KEY) as? JSONArray).objects().take(HISTORY_LIMIT))
        private set
    var compared by mutableStateOf<List<JSONObject?>>(listOf(null, null))
        private set

    private var opening: Job? = null
    private var guess: Job? = null
    private var ranging: Job? = null
    private var evaluation: Job? = null

    fun open() {
        if (lookups != null || opening?.isActive == true) return
        failure = null
        opening = scope.launch {
            try {
                lookups = Lookups.load()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                failure = e.message ?: e.toString()
            }
        }
    }

    fun setMode(full: Boolean) {
        evaluation?.cancel()
        evaluating = false
        this.full = full
        simpleResult = null
        fullResult = null
        Settings.setPref(STATE_KEY, JSONObject().put("activeMode", if (full) "full" else "simple"))
    }

    fun edit(next: GemEntry) {
        val old = gem
        gem = next.bounded()
        guess?.cancel()
        guessing = false
        val valuesChanged = old.stats.map { it.value } != gem.stats.map { it.value }
        val framed = old.copy(stats = emptyList()) != gem.copy(stats = emptyList())
        if ((valuesChanged || framed) && gem.valued && !gem.complete) guess(silent = true)
        if (framed || old.stats.map { it.kind to it.extra } != gem.stats.map { it.kind to it.extra }) refreshRanges()
    }

    fun guess(silent: Boolean = false) {
        if (!gem.valued) return
        guess?.cancel()
        guess = scope.launch { guessNow(silent) }
    }

    private suspend fun guessNow(silent: Boolean) {
        guessing = true
        try {
            val data = Core.request("guess_gem_stats", gem.payload())
            val kinds = data.getJSONArray("guessed_types")
            gem = gem.copy(stats = gem.stats.mapIndexed { i, stat -> if (i < kinds.length()) stat.copy(kind = kinds.getInt(i)) else stat }).spread(data.getJSONArray("guessed_distribution"))
            refreshRanges()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            if (!silent) problem("gems.gem_evaluator.could_not_guess_stats_error", e)
        }
        guessing = false
    }

    fun submit() {
        if (evaluating) return
        if (!full) {
            val rank = Fmt.number(powerRank)
            val level = if (simpleGem.level.isBlank()) 1.0 else Fmt.number(simpleGem.level)
            if (!(rank > 0 && level > 0)) return Notices.show(t("gems.gem_evaluator.fill_in_power_rank_and_level_before_eval_8bc743"), error = true)
            return run { simpleResult = Core.request("evaluate_gem_simple", JSONObject().put("type", simpleGem.type).put("tier", simpleGem.tier).put("power_rank", rank).put("level", level)) }
        }
        guess?.cancel()
        guessing = false
        run {
            if (!gem.complete && gem.valued) guessNow(silent = true)
            if (gem.complete) evaluate() else Notices.show(t("gems.gem_evaluator.fill_in_all_three_stat_rows_before_evalu_03eb62"), error = true)
        }
    }

    private fun run(work: suspend () -> Unit) {
        evaluating = true
        evaluation = scope.launch {
            try {
                work()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                problem("gems.gem_evaluator.could_not_evaluate_gem_error", e)
            }
            evaluating = false
        }
    }

    private suspend fun evaluate() {
        val payload = gem.payload()
        val data = Core.request("evaluate_gem", payload)
        gem = gem.spread(data.optJSONArray("guessed_distribution"))
        next = null
        fullResult = FullResult(payload, data)
        val first = data.getJSONArray("results").optJSONObject(0) ?: return
        val item = entry(payload, first)
        history = (listOf(item) + history.filter { it.text("hash") != item.text("hash") }).take(HISTORY_LIMIT)
        keepHistory()
        refreshRanges()
        next = quiet("simulate_next_focus", gem.payload())
    }

    private fun refreshRanges() {
        ranging?.cancel()
        val now = gem
        val element = if (now.stats.any { it.kind == LIGHT }) 4 else 1
        ranging = scope.launch {
            ranges = coroutineScope {
                now.stats.map { stat ->
                    async {
                        stat.kind?.let { kind ->
                            quiet(
                                "get_gem_stat_range",
                                JSONObject().put("tier", now.tier).put("type", now.type).put("stat_type", kind).put("element", element)
                                    .put("level", now.levelNumber).put("extra_containers", stat.extra),
                            )?.let { it.getDouble("min_value") to it.getDouble("max_value") }
                        }
                    }
                }.awaitAll()
            }
        }
    }

    /** A hint that is left out when core has none. */
    private suspend fun quiet(command: String, payload: JSONObject): JSONObject? = try {
        Core.reply(command, payload).optJSONObject("data")
    } catch (e: CoreException) {
        android.util.Log.w("btt", "${e.message}")
        null
    }

    fun restore(entry: JSONObject) {
        val saved = entry.getJSONObject("payload")
        val stats = saved.getJSONArray("stats").objects().map { StatEntry(it.getInt("type"), Fmt.js(it.getDouble("value")), it.optInt("extra_containers")) }
        guess?.cancel()
        setMode(full = true)
        gem = GemEntry(saved.getInt("type"), saved.getInt("tier"), Fmt.js(saved.getDouble("level")), stats)
        submit()
    }

    fun forget(entry: JSONObject) {
        val hash = entry.text("hash")
        history = history.filter { it.text("hash") != hash }
        compared = compared.map { if (it?.text("hash") == hash) null else it }
        keepHistory()
    }

    fun forgetAll() {
        history = emptyList()
        compared = listOf(null, null)
        keepHistory()
    }

    fun pin(entry: JSONObject, slot: Int) {
        compared = compared.mapIndexed { i, held -> if (i == slot) entry else held }
    }

    fun pinResult(slot: Int) {
        val result = fullResult ?: return
        result.data.getJSONArray("results").optJSONObject(0)?.let { pin(entry(result.payload, it), slot) }
    }

    fun swap() {
        compared = compared.reversed()
    }

    fun closeCompare() {
        compared = listOf(null, null)
    }

    private fun keepHistory() = Settings.setPref(HISTORY_KEY, JSONArray(history))

    private fun problem(key: String, e: Exception) = Notices.show(t(key, "error" to e.reason), error = true)

    companion object {
        const val LIGHT = 7
        private const val STATE_KEY = "state_gem_evaluator"
        private const val HISTORY_KEY = "gem_evaluator_history_v1"
        private const val HISTORY_LIMIT = 20

        /** The web app's saved form of an evaluated gem. */
        fun entry(payload: JSONObject, result: JSONObject): JSONObject {
            val summary = JSONObject()
            listOf("type", "type_name", "tier", "level", "quality_percent", "calculated_power_rank", "element", "restriction_name")
                .forEach { summary.put(it, result.opt(it) ?: JSONObject.NULL) }
            summary.put("stat_names", JSONArray(result.getJSONArray("stats").objects().map { it.getString("display_name") }))
            return JSONObject().put("hash", hash(payload)).put("savedAt", System.currentTimeMillis()).put("payload", payload).put("summary", summary)
        }

        fun hash(payload: JSONObject): String {
            fun JSONObject.js(key: String) = Fmt.js(getDouble(key))
            val stats = payload.getJSONArray("stats").objects().joinToString("|") { "${it.js("type")}:${it.js("value")}:${it.js("extra_containers")}" }
            return "${payload.js("type")}:${payload.js("tier")}:${payload.js("level")}:$stats"
        }
    }
}
