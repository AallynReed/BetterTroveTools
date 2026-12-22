package net.aallyn.btt.gems

import net.aallyn.btt.Core
import org.json.JSONObject

/** Core's `(id, name)` tables for gems, each in id order. */
class Lookups(data: JSONObject) {
    val types = table(data, "types")
    val elements = table(data, "elements")
    val tiers = table(data, "tiers")
    val restrictions = table(data, "restrictions")
    val statTypes = table(data, "stat_types")
    val augments = table(data, "augment_types")

    private fun table(data: JSONObject, key: String): List<Pair<Int, String>> {
        val names = data.getJSONObject(key)
        return names.keys().asSequence().map { names.getInt(it) to it }.sortedBy { it.first }.toList()
    }

    companion object {
        suspend fun load() = Lookups(Core.request("get_gem_lookups"))
    }
}

fun List<Pair<Int, String>>.named(id: Int): String? = firstOrNull { it.first == id }?.second
