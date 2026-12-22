package net.aallyn.btt.gems

import net.aallyn.btt.t
import org.json.JSONArray
import org.json.JSONObject

enum class Pane { Inventory, Equipped }

data class Spot(val pane: Pane, val index: Int)

/** Why a gem cannot go into an equipped slot. */
sealed class Refusal : Exception() {
    class Element(val element: Int) : Refusal()
    class Type(val type: Int) : Refusal()
    class Ability : Refusal()
}

fun JSONObject.sameGem(other: JSONObject?) = other != null && opt("id") == other.opt("id")

/** The name and value of a gem's stat, or "Stat n" when it has none. */
fun JSONObject.statAt(index: Int): Pair<String, Double?> {
    val held = optJSONArray("stat_values")?.optJSONObject(index)
    val name = held?.keys()?.asSequence()?.firstOrNull() ?: return "${t("gems.gem_evaluator.stat")} ${index + 1}" to null
    return name to (held.opt(name) as? Number)?.toDouble()
}

private fun truthy(value: Any?) = when (value) {
    null, JSONObject.NULL, false, "" -> false
    is Number -> value.toDouble() != 0.0
    else -> true
}

/**
 * The simulator's gems, as the web app saves them, and the gem being worked on. That gem has no
 * `source` while it is in no slot. `elements` is core's element ids in order, one row of slots each.
 */
data class GemStorage(
    val elements: List<Int>,
    val inventory: List<JSONObject?> = List(INVENTORY) { null },
    val equipped: List<JSONObject?> = List(EQUIPPED) { null },
    val toggles: Map<String, Any> = emptyMap(),
    val selected: JSONObject? = null,
    val source: Spot? = null,
) {
    fun at(spot: Spot): JSONObject? = (if (spot.pane == Pane.Inventory) inventory else equipped)[spot.index]

    fun with(spot: Spot, gem: JSONObject?): GemStorage {
        fun List<JSONObject?>.put() = mapIndexed { i, held -> if (i == spot.index) gem else held }
        return if (spot.pane == Pane.Inventory) copy(inventory = inventory.put()) else copy(equipped = equipped.put())
    }

    fun buffed(element: Any?) = truthy(toggles[element.toString()])

    /** Whether the gem being worked on is in a slot. True when there is none. */
    val stored get() = selected == null || (inventory + equipped).any { selected.sameGem(it) }

    fun check(gem: JSONObject, index: Int) {
        val element = elements[index / 3]
        val type = typeAt(index)
        if (gem.optInt("element") != element) throw Refusal.Element(element)
        if (gem.optInt("type") != type) throw Refusal.Type(type)
        val ability = gem.opt("ability")
        if (truthy(ability) && equipped.withIndex().any { (i, held) -> i != index && held?.opt("ability") == ability }) throw Refusal.Ability()
    }

    fun fits(gem: JSONObject, index: Int) = try {
        check(gem, index)
        true
    } catch (e: Refusal) {
        false
    }

    /** Moves the gem at `from`, or the one being worked on, to `to`, swapping with what is there. */
    fun place(from: Spot?, to: Spot): GemStorage {
        val origin = from ?: source
        val moved = (if (from != null) at(from) else selected) ?: return this
        if (origin == to) return this
        val target = at(to)
        if (to.pane == Pane.Equipped) check(moved, to.index)
        if (origin == null) {
            val placed = with(to, moved)
            return if (target == null) placed.copy(source = to) else placed.copy(selected = target)
        }
        if (to.pane == Pane.Inventory && origin.pane == Pane.Equipped && target != null) check(target, origin.index)
        val swapped = with(origin, target).with(to, moved)
        return when {
            selected == null -> swapped
            target != null && selected.sameGem(target) -> swapped.copy(source = origin)
            selected.sameGem(moved) -> swapped.copy(source = to)
            else -> swapped
        }
    }

    fun trash(spot: Spot?): GemStorage {
        val slot = spot ?: source
        val gem = slot?.let(::at)
        val left = if (slot == null) this else with(slot, null)
        val clears = spot == null || (selected != null && selected.sameGem(gem))
        return if (clears) left.copy(selected = null, source = null) else left
    }

    /** Puts the updated gems wherever a gem with the same id is. */
    fun update(gems: List<JSONObject>): GemStorage {
        val byId = gems.associateBy { it.opt("id") }
        fun JSONObject?.fresh() = this?.let { byId[it.opt("id")] ?: it }
        return copy(inventory = inventory.map { it.fresh() }, equipped = equipped.map { it.fresh() }, selected = selected.fresh())
    }

    /** The equipped gems' Power Rank and stats, with 10% more for each element that is switched on. */
    fun totals(): Pair<Double, List<Pair<String, Double>>> {
        val stats = sortedMapOf<String, Double>()
        var rank = 0.0
        equipped.filterNotNull().forEach { gem ->
            val factor = if (buffed(gem.opt("element"))) 1.10 else 1.0
            repeat(gem.optJSONArray("stats")?.length() ?: 0) { i ->
                val (name, value) = gem.statAt(i)
                stats[name] = (stats[name] ?: 0.0) + (value ?: Double.NaN) * factor
            }
            rank += gem.optDouble("power_rank", 0.0) * factor
        }
        return Fmt.round(rank) to stats.toList().filter { it.second > 0 }
    }

    fun json(): JSONObject {
        fun List<JSONObject?>.array() = JSONArray(map { it ?: JSONObject.NULL })
        return JSONObject().put("inventory", inventory.array()).put("equipped", equipped.array()).put("toggles", JSONObject(toggles))
    }

    companion object {
        const val INVENTORY = 104
        const val EQUIPPED = 12

        /** Each row holds two Lesser gems and then an Empowered one. */
        fun typeAt(index: Int) = if (index % 3 == 2) 2 else 1

        fun read(saved: JSONObject, elements: List<Int>): GemStorage {
            fun slots(key: String, size: Int) = saved.optJSONArray(key).let { held -> List(maxOf(size, if (key == "equipped") held?.length() ?: 0 else 0)) { held?.optJSONObject(it) } }
            val toggles = LinkedHashMap<String, Any>()
            saved.optJSONObject("toggles")?.let { held -> held.keys().forEach { toggles[it] = held.get(it) } }
            elements.forEach { toggles.getOrPut(it.toString()) { true } }
            return GemStorage(elements, slots("inventory", INVENTORY), slots("equipped", EQUIPPED), toggles)
        }
    }
}
