package net.aallyn.btt.gems

import net.aallyn.btt.Core

/** Saved star chart builds as `(name, code)`, in saved order. */
suspend fun starChartTemplates(): List<Pair<String, String>> {
    val saved = Core.request("get_star_chart_templates")
    return saved.keys().asSequence().map { it to saved.getString(it) }.toList()
}
