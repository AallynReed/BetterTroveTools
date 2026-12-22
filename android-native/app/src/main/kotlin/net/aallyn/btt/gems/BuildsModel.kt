package net.aallyn.btt.gems

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.aallyn.btt.Core
import net.aallyn.btt.Notices
import net.aallyn.btt.Settings
import net.aallyn.btt.t
import org.json.JSONObject

data class BuildsConfig(
    val character: String = "Boomeranger",
    val subclass: String = "Knight",
    val buildType: String = "Light",
    val ally: String = NO_ALLY,
    val allyBuff: Boolean = true,
    val food: String = "",
    val light: Double = 0.0,
    val critRolls: Double = 3.0,
    val berserker: Boolean = false,
    val litany: Boolean = false,
    val subclassActive: Boolean = false,
    val noFace: Boolean = false,
    val starChart: String = "",
    val bountyHunt: Boolean = true,
    val precise: Boolean = false,
    val weaponCrit: Boolean = false,
    val ringCrit: Boolean = false,
    val hatHealth: Boolean = false,
    val faceHealth: Boolean = false,
) {
    val health get() = buildType == "Health"

    /** The names the web app saves and core reads. */
    fun json(): JSONObject = JSONObject()
        .put("character", character).put("subclass", subclass).put("build_type", buildType)
        .put("ally", ally).put("ally_buff", allyBuff).put("food", food)
        .put("light", light).put("critical_damage_count", critRolls)
        .put("berserker_battler", berserker).put("litany", litany).put("subclass_active", subclassActive).put("no_face", noFace)
        .put("star_chart", starChart).put("bounty_hunt", bountyHunt).put("high_precision", precise)
        .put("weapon_ch", weaponCrit).put("ring_ch", ringCrit).put("hat_health", hatHealth).put("face_health", faceHealth)

    companion object {
        const val NO_ALLY = "boot_clown"

        /** Anything missing or of another type keeps its default. */
        fun read(saved: JSONObject): BuildsConfig {
            val base = BuildsConfig()
            fun text(key: String, other: String) = saved.opt(key) as? String ?: other
            fun flag(key: String, other: Boolean) = saved.opt(key) as? Boolean ?: other
            fun number(key: String, other: Double) = (saved.opt(key) as? Number)?.toDouble() ?: other
            return BuildsConfig(
                character = text("character", base.character),
                subclass = text("subclass", base.subclass),
                buildType = text("build_type", base.buildType),
                ally = text("ally", base.ally),
                allyBuff = flag("ally_buff", base.allyBuff),
                food = text("food", base.food),
                light = number("light", base.light),
                critRolls = number("critical_damage_count", base.critRolls),
                berserker = flag("berserker_battler", base.berserker),
                litany = flag("litany", base.litany),
                subclassActive = flag("subclass_active", base.subclassActive),
                noFace = flag("no_face", base.noFace),
                starChart = text("star_chart", base.starChart),
                bountyHunt = flag("bounty_hunt", base.bountyHunt),
                precise = flag("high_precision", base.precise),
                weaponCrit = flag("weapon_ch", base.weaponCrit),
                ringCrit = flag("ring_ch", base.ringCrit),
                hatHealth = flag("hat_health", base.hatHealth),
                faceHealth = flag("face_health", base.faceHealth),
            )
        }
    }
}

class Build(
    val rank: Int,
    val layout: String,
    val baseDamage: Double,
    val critDamage: Double,
    val light: Double,
    val bonusDamage: Double,
    val critBonus: Double,
    val totalDamage: Double,
    val classBonus: Double,
    val coefficient: Double,
)

class Split(val critHit: Double, val health: Double, val healthPercent: Double)

class HealthBuild(
    val rank: Int,
    val layout: String,
    val critHit: Double,
    val flatHealth: Double,
    val healthPercent: Double,
    val health: Double,
    val empowered: Split,
    val lesser: Split,
)

class HealthPlan(val baseCritHit: Double?, val results: List<HealthBuild>)

class ChartStat(val name: String, val flat: Double, val percent: Double)

/** `bounty` is the Bounty Hunt damage percent, when the build has it. */
class ChartSummary(val nodes: Int, val stats: List<ChartStat>, val bounty: Double?)

sealed interface ChartCode {
    data object Empty : ChartCode
    data object Parsing : ChartCode
    data object Invalid : ChartCode
    class Parsed(val summary: ChartSummary) : ChartCode
}

/** Gem Builds' inputs and what core ranks for them. */
class BuildsModel(private val scope: CoroutineScope) {
    var config by mutableStateOf(BuildsConfig())
        private set
    var modifiersOpen by mutableStateOf(false)
        private set
    var tipsDismissed by mutableStateOf(false)
        private set

    /** `(value, name)` pairs. */
    var classes by mutableStateOf<List<Pair<String, String>>>(emptyList())
        private set
    var foods by mutableStateOf<List<Pair<String, String>>>(emptyList())
        private set
    var allies by mutableStateOf<List<Pair<String, String>>>(emptyList())
        private set
    var templates by mutableStateOf<List<Pair<String, String>>>(emptyList())
        private set
    var chart by mutableStateOf<ChartCode>(ChartCode.Empty)
        private set

    var builds by mutableStateOf<List<Build>>(emptyList())
        private set
    var health by mutableStateOf<HealthPlan?>(null)
        private set
    var busy by mutableStateOf(true)
        private set
    var failure by mutableStateOf<String?>(null)
        private set
    var page by mutableStateOf(0)
    var healthPage by mutableStateOf(0)

    private var ready = false
    private var opening = false
    private var revision = 0
    private var parses = 0
    private val work = Channel<Unit>(Channel.CONFLATED)

    val template: String get() = templates.firstOrNull { config.starChart.isNotEmpty() && it.second == config.starChart }?.first.orEmpty()
    val bounty: Double? get() = (chart as? ChartCode.Parsed)?.summary?.bounty

    init {
        (Settings.pref(STATE_KEY) as? JSONObject)?.let { saved ->
            config = BuildsConfig.read(saved.optJSONObject("config") ?: saved)
            saved.optJSONObject("ui")?.let {
                modifiersOpen = it.optBoolean("modifiersOpen")
                tipsDismissed = it.optBoolean("tipsDismissed")
            }
        }
        scope.launch {
            for (ignored in work) {
                delay(DEBOUNCE)
                work.tryReceive()
                calculate()
            }
        }
        parse()
    }

    /** Called each time the tab shows. The lists load once; the templates can change in the Star Chart. */
    fun open() {
        if (opening) return
        opening = true
        scope.launch {
            try {
                if (!ready) {
                    classes = Core.reply("get_trove_classes").getJSONArray("data").objects().map { it.getString("value") to it.getString("name") }
                    foods = named("get_food_data")
                    allies = named("get_ally_data")
                    if (allies.none { it.first == config.ally }) config = config.copy(ally = BuildsConfig.NO_ALLY)
                    ready = true
                    work.trySend(Unit)
                }
                templates = starChartTemplates()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (!ready) {
                    failure = e.message ?: e.toString()
                    busy = false
                }
                Notices.show(e.message ?: e.toString(), error = true)
            } finally {
                opening = false
            }
        }
    }

    fun change(edit: BuildsConfig.() -> BuildsConfig) {
        val next = config.edit()
        if (next == config) return
        val code = next.starChart != config.starChart
        config = next
        persist()
        if (code) parse()
        recalculate()
    }

    /** The two classes are never the same: picking the other one's class moves it. */
    fun pickClass(value: String) = change { copy(character = value, subclass = if (subclass == value) otherThan(value) else subclass) }

    fun pickSubclass(value: String) = change { copy(subclass = value, character = if (character == value) otherThan(value) else character) }

    fun pickTemplate(name: String) = change { copy(starChart = templates.firstOrNull { it.first == name }?.second.orEmpty()) }

    fun toggleModifiers() {
        modifiersOpen = !modifiersOpen
        persist()
    }

    fun dismissTips() {
        tipsDismissed = true
        persist()
    }

    /** Changes only the saved tips flag: the rest may not have loaded yet. */
    fun showTips() {
        tipsDismissed = false
        val saved = Settings.pref(STATE_KEY) as? JSONObject ?: return
        val ui = saved.optJSONObject("ui") ?: return
        Settings.setPref(STATE_KEY, saved.put("ui", ui.put("tipsDismissed", false)))
    }

    private fun otherThan(value: String) = classes.first { it.first != value }.first

    private suspend fun named(command: String): List<Pair<String, String>> {
        val data = Core.request(command)
        return data.keys().asSequence().map { key -> key to data.getJSONObject(key).text("qualified_name").ifEmpty { key } }.toList()
    }

    private fun persist() = Settings.setPref(
        STATE_KEY,
        JSONObject()
            .put("config", config.json().put("scTemplate", if (template.isEmpty()) "" else config.starChart))
            .put("ui", JSONObject().put("modifiersOpen", modifiersOpen).put("tipsDismissed", tipsDismissed)),
    )

    private fun parse() {
        val seq = ++parses
        val code = config.starChart
        chart = if (code.isEmpty()) ChartCode.Empty else ChartCode.Parsing
        if (code.isEmpty()) return
        scope.launch {
            val parsed = try {
                val data = Core.request("parse_star_chart_code", code)
                if (data.optInt("paths_count") > 0) ChartCode.Parsed(summary(data)) else ChartCode.Invalid
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                android.util.Log.w("btt", "star chart code: ${e.message}")
                ChartCode.Invalid
            }
            if (seq != parses) return@launch
            chart = parsed
            if (bounty != null && config.bountyHunt) recalculate()
        }
    }

    private fun summary(data: JSONObject): ChartSummary {
        val stats = data.optJSONObject("stats") ?: JSONObject()
        val bounty = data.optJSONObject("bounty_hunt")?.takeIf { it.optBoolean("available") }
        return ChartSummary(
            data.getInt("paths_count"),
            SHOWN_STATS.mapNotNull { name -> stats.optJSONObject(name)?.let { ChartStat(name, it.optDouble("flat", 0.0), it.optDouble("pct", 0.0)) } },
            bounty?.let { maxOf(it.optDouble("physical", 0.0), it.optDouble("magic", 0.0)) },
        )
    }

    private fun recalculate() {
        revision++
        if (ready) work.trySend(Unit)
    }

    private suspend fun calculate() {
        val asked = revision
        val current = config
        busy = true
        val input = current.json().put("bounty_hunt", bounty != null && current.bountyHunt)
        val outcome = attempt { withContext(Dispatchers.Default) { Core.request("calculate_gem_builds", input).getJSONArray("builds").objects().map(::build) } }
        if (asked != revision) return
        failure = outcome.exceptionOrNull()?.let { it.message ?: it.toString() }
        builds = outcome.getOrDefault(emptyList())
        page = 0
        val plan = if (current.health || failure != null) null else {
            val gear = current.json().put("star_chart", current.starChart.ifEmpty { JSONObject.NULL })
            attempt { withContext(Dispatchers.Default) { plan(Core.request("optimize_gem_health", gear)) } }
        }
        if (asked != revision) return
        plan?.exceptionOrNull()?.let { Notices.show(it.message ?: it.toString(), error = true) }
        health = plan?.getOrNull()
        healthPage = 0
        busy = false
    }

    private inline fun <T> attempt(get: () -> T): Result<T> = try {
        Result.success(get())
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        Result.failure(e)
    }

    private fun build(row: JSONObject) = Build(
        rank = row.getInt("rank"),
        layout = row.getString("layout"),
        baseDamage = row.getDouble("base_dmg"),
        critDamage = row.getDouble("crit_dmg"),
        light = row.getDouble("light"),
        bonusDamage = row.getDouble("bonus_dmg"),
        critBonus = row.getDouble("crit_bonus"),
        totalDamage = row.getDouble("total_dmg"),
        classBonus = if (row.isNull("class_bonus")) 0.0 else row.getDouble("class_bonus"),
        coefficient = row.getDouble("coefficient"),
    )

    private fun plan(data: JSONObject) = HealthPlan(
        data.optJSONObject("base")?.getDouble("critical_hit"),
        data.getJSONArray("results").objects().map { row ->
            fun split(key: String) = row.getJSONObject(key).let { Split(it.getDouble("critical_hit"), it.getDouble("maximum_health"), it.getDouble("maximum_health_per")) }
            HealthBuild(
                rank = row.getInt("rank"),
                layout = row.getString("layout"),
                critHit = row.getDouble("critical_hit"),
                flatHealth = row.getDouble("maximum_health"),
                healthPercent = row.getDouble("maximum_health_per"),
                health = row.getDouble("health"),
                empowered = split("empowered"),
                lesser = split("lesser"),
            )
        },
    )

    private companion object {
        const val STATE_KEY = "state_gem_builds"
        const val DEBOUNCE = 300L
        val SHOWN_STATS = listOf("Physical Damage", "Magic Damage", "Critical Damage", "Critical Hit", "Light")
    }
}

/** "9/0/0/18 + 3/0/0/1/1/4" reads "9/0 0/18 + 3/0/0 1/1/4". */
fun layoutText(layout: String): String = layout.split(" + ").joinToString(" + ") { segment ->
    val parts = segment.trim().split('/')
    if (parts.size == 4 || parts.size == 6) parts.chunked(parts.size / 2).joinToString(" ") { it.joinToString("/") } else parts.joinToString("/")
}

/** One gem group of a layout: how many boosts go on each stat. */
class GemGroup(val name: String, val boosts: List<Pair<String, String>>)

fun layoutGroups(layout: String, health: Boolean): List<GemGroup> {
    val stats = (if (health) listOf("gems.gem_builds.stat_health", "gems.gem_builds.stat_health_pct") else listOf("gems.gem_builds.stat_damage", "gems.gem_builds.stat_crit_damage")) + "common.light"
    val halves = layout.split(" + ").flatMap { segment -> segment.trim().split('/').let { it.chunked(it.size / 2) } }
    return listOf("empowered", "lesser", "cosmic_empowered", "cosmic_lesser").zip(halves) { name, numbers ->
        GemGroup(t("gems.gem_builds.group_$name"), numbers.zip(stats) { n, stat -> n to t(stat) })
    }
}

/** How far `other` is below `best`, in percent. */
fun gap(best: Double, other: Double) = (best - other) / best * 100

fun lead(builds: List<Build>): Double? = builds.getOrNull(1)?.let { (builds[0].coefficient - it.coefficient) / it.coefficient * 100 }

/** What a build gains and gives up against the best one. */
fun verdict(builds: List<Build>, build: Build, precise: Boolean): String {
    if (build.rank == 1) {
        val lead = lead(builds) ?: return t("gems.gem_builds.highest_coefficient_for_your_current_set_d2b906")
        return t("gems.gem_builds.highest_coefficient_for_your_current_set_ea1fda", "value" to Fmt.dec(lead, 3, precise))
    }
    val best = builds.first()
    val light = build.light - best.light
    val crit = build.critDamage - best.critDamage
    val damage = (build.totalDamage - best.totalDamage).let { if (precise) it else Fmt.round(it) }
    fun part(id: String, value: String) = t("gems.gem_builds.$id", "value" to value)
    val parts = listOfNotNull(
        if (light > 0) part("gains_value_light", Fmt.num(light, precise)) else null,
        if (crit > 0) part("gains_value_crit_damage", Fmt.dec(crit, 1, precise)) else null,
        if (damage > 0) part("gains_value_total_damage", Fmt.num(damage, precise)) else null,
        if (light < 0) part("gives_up_value_light", Fmt.num(-light, precise)) else null,
        if (crit < 0) part("gives_up_value_crit_damage", Fmt.dec(-crit, 1, precise)) else null,
    )
    val tradeoff = parts.take(2).joinToString(", ").ifEmpty { t("gems.gem_builds.changes_the_stat_spread_without_a_major_309ba4") }
    return t("gems.gem_builds.this_build_is_value_behind_the_best_but_00d201", "value" to Fmt.dec(gap(best.coefficient, build.coefficient), 3, precise), "tradeoff" to tradeoff)
}

/** A build's figures as `(name, value)`. */
fun figures(build: Build, precise: Boolean): List<Pair<String, String>> = listOf(
    t("common.light") to Fmt.num(build.light, precise),
    t("gems.gem_builds.base_dmg") to Fmt.int(build.baseDamage, precise),
    t("gems.gem_builds.bonus_dmg") to "${Fmt.dec(build.bonusDamage, 2, precise)}%" + if (build.classBonus != 0.0) " + ${Fmt.js(build.classBonus)}%" else "",
    t("gems.gem_builds.crit_dmg") to "${Fmt.dec(build.critDamage, 1, precise)}%" + if (build.critBonus != 0.0) " + ${Fmt.dec(build.critBonus, 1, precise)}%" else "",
    t("gems.gem_builds.total_dmg") to Fmt.int(build.totalDamage, precise),
    t("gems.gem_builds.coefficient") to Fmt.num(build.coefficient, precise),
)

fun statBlock(build: Build, precise: Boolean): String =
    (listOf(t("gems.gem_builds.build_rank") to "#${build.rank}", t("gems.gem_builds.build") to layoutText(build.layout)) + figures(build, precise)).joinToString("\n") { "${it.first}: ${it.second}" }

/** The same file the desktop and web apps write, byte order mark included. */
fun buildsCsv(builds: List<Build>, precise: Boolean): String = buildString {
    append("\uFEFFRank,Build Layout,Light,Base Dmg,Bonus Dmg (%),Total Dmg,Crit Dmg (%),Crit Dmg Bonus (%),Coefficient\n")
    fun cell(v: Double) = Fmt.js(if (precise) v else Fmt.round(v))
    builds.forEach {
        val row = listOf(
            it.rank.toString(), it.layout, Fmt.js(it.light), cell(it.baseDamage), Fmt.dec(it.bonusDamage, 2, precise),
            cell(it.totalDamage), Fmt.dec(it.critDamage, 1, precise), Fmt.dec(it.critBonus, 1, precise), Fmt.js(it.coefficient),
        )
        append(row.joinToString(",")).append('\n')
    }
}
