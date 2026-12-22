package net.aallyn.btt.reminders

import org.json.JSONArray
import org.json.JSONObject

const val MIN_LEAD = 5
const val MAX_LEAD = 1440
private const val DEFAULT_LEAD = 15

/** The rotations a reminder can be set for, in the order Settings lists them. */
enum class Rotation(val id: String, val choiceKey: String? = null, val choices: List<Pair<String, String>> = emptyList()) {
    Corruxion("corruxion"),
    Fluxion("fluxion", "phases", listOf("voting" to "notifications.fluxion.phase_voting", "selling" to "notifications.fluxion.phase_selling")),
    Mana("mana"),
    Stampy("stampy"),
    Gardening("gardening", "cycles", listOf("2" to "notifications.gardening.cycle_2", "3" to "notifications.gardening.cycle_3")),
    WeeklyBuff("weekly_buff"),
    ChaosChest("chaos_chest"),
    D15("d15", "biomes"),
    DailyReset("daily_reset"),
}

/** One rotation's settings. `chosen` holds its picked phases, cycles or biomes. */
data class Rule(val enabled: Boolean, val lead: Int, val onTime: Boolean, val chosen: Set<String>)

/** `settings.notifications`, in the shape web/js/settings.js reads and writes. */
data class ReminderConfig(val enabled: Boolean, val rules: Map<Rotation, Rule>) {
    /** Writes this over `saved`, leaving keys it does not know as they are. */
    fun into(saved: JSONObject): JSONObject {
        val types = saved.optJSONObject("types") ?: JSONObject()
        for ((rotation, rule) in rules) {
            val type = types.optJSONObject(rotation.id) ?: JSONObject()
            type.put("enabled", rule.enabled).put("lead_minutes", rule.lead).put("on_time", rule.onTime)
            if (rotation.choiceKey != null) type.put(rotation.choiceKey, JSONArray(rule.chosen))
            types.put(rotation.id, type)
        }
        return saved.put("enabled", enabled).put("types", types)
    }

    companion object {
        fun of(saved: JSONObject): ReminderConfig {
            val shared = lead(saved)
            val types = saved.optJSONObject("types") ?: JSONObject()
            return ReminderConfig(
                saved.opt("enabled") == true,
                Rotation.entries.associateWith { rotation ->
                    val type = types.optJSONObject(rotation.id) ?: JSONObject()
                    val chosen = rotation.choiceKey?.let(type::optJSONArray)
                    Rule(
                        type.opt("enabled") == true,
                        lead(type) ?: shared ?: DEFAULT_LEAD,
                        type.opt("on_time") == true,
                        if (chosen == null) rotation.choices.map { it.first }.toSet() else (0 until chosen.length()).map { chosen.get(it).toString() }.toSet(),
                    )
                },
            )
        }

        /** Older settings kept one lead time for every rotation at the top. */
        private fun lead(from: JSONObject): Int? = from.optDouble("lead_minutes").takeIf(Double::isFinite)?.toInt()?.coerceAtLeast(MIN_LEAD)
    }
}
