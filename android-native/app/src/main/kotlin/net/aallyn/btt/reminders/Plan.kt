package net.aallyn.btt.reminders

import java.time.Instant
import java.time.ZoneOffset
import net.aallyn.btt.t
import org.json.JSONArray
import org.json.JSONObject

/** One notification to show at `at`, in epoch seconds. */
data class Reminder(val id: Int, val at: Long, val title: String, val body: String)

private const val HOUR = 3600L
private const val DAY = 24 * HOUR
private const val WEEK = 7 * DAY
private const val MAX_PENDING = 50
const val PLAN_DAYS = 14

/** The first Tuesday of the chaos chest weeks, at the 11:00 UTC server reset. */
private const val CHAOS_BASE = 1689638400L + 11 * HOUR

/** When a rotation starts, with the texts for a reminder before it and one on time. */
private class Start(val at: Long, val key: String, val lead: (Int) -> Pair<String, String>, val now: () -> Pair<String, String>)

/** What core and the data files say about the coming days. */
class Schedule(val calendar: JSONArray, val d15: JSONArray, val dailyBuffs: JSONObject)

/** FNV-1a, as web/js/notifications.js numbers its reminders. */
fun reminderId(key: String): Int = key.fold(-2128831035) { h, c -> (h xor c.code) * 16777619 } and 0x7fffffff

private fun JSONArray.items() = (0 until length()).map(::getJSONObject)

private fun starts(rotation: Rotation, rule: Rule, schedule: Schedule, from: Long, until: Long): List<Start> {
    val n = "notifications.${rotation.id}"
    fun events(type: String) = schedule.calendar.items().filter { it.getString("type") == type }
    fun biomes(event: JSONObject) = event.getJSONArray("biome_names").let { list -> (0 until list.length()).joinToString(", ") { t(list.getString(it)) } }

    /** Titles come in a pair, `suffix` telling apart the kinds of one rotation. The body is a pair too unless given. */
    fun start(at: Long, key: String, suffix: String = "", body: String? = null) = Start(
        at,
        key,
        { minutes -> t("$n.title_lead$suffix", "minutes" to "$minutes") to (body ?: t("$n.body_lead", "minutes" to "$minutes")) },
        { t("$n.title_start$suffix") to (body ?: t("$n.body_start")) },
    )

    return when (rotation) {
        Rotation.Corruxion -> events("corruxion").map { start(it.getLong("start"), "corruxion:${it.getLong("start")}") }
        Rotation.Fluxion -> rule.chosen.flatMap { phase ->
            val name = if (phase == "voting") "Fluxion (Voting)" else "Fluxion (Selling)"
            events("fluxion").filter { it.getString("name") == name }.map { start(it.getLong("start"), "fluxion:$phase:${it.getLong("start")}", "_$phase") }
        }
        Rotation.Mana -> events("mana").map { start(it.getLong("start"), "mana:${it.getLong("start")}", body = biomes(it)) }
        Rotation.Stampy -> events("stampy").map { start(it.getLong("start"), "stampy:${it.getLong("start")}", body = biomes(it)) }
        Rotation.Gardening -> rule.chosen.flatMap { cycle ->
            events("gardening_$cycle").map { start(it.getLong("start"), "gardening_$cycle:${it.getLong("start")}", "_$cycle") }
        }
        Rotation.WeeklyBuff -> events("weekly_buff").map { start(it.getLong("start"), "weekly_buff:${it.getLong("start")}", body = t(it.getString("name"))) }
        Rotation.ChaosChest -> generateSequence(CHAOS_BASE + Math.floorDiv(from - CHAOS_BASE, WEEK) * WEEK) { it + WEEK }.takeWhile { it < until }.map { start(it, "chaos_chest:$it") }.toList()
        Rotation.D15 -> schedule.d15.items().mapNotNull { slot ->
            val hit = slot.getJSONArray("biomes").items().map { it.getString("name") }.filter { it in rule.chosen }
            if (hit.isEmpty()) null else start(slot.getLong("start"), "d15:${slot.getLong("start")}", body = hit.joinToString(", ") { t(it) })
        }
        Rotation.DailyReset -> generateSequence(Math.floorDiv(from, DAY) * DAY + 11 * HOUR) { it + DAY }.takeWhile { it < until }.map { at ->
            val weekday = Instant.ofEpochSecond(at).atOffset(ZoneOffset.UTC).dayOfWeek.value - 1
            val buff = schedule.dailyBuffs.optJSONObject("$weekday")?.optString("name").orEmpty()
            start(at, "daily_reset:$at", body = if (buff.isEmpty()) t("$n.body_plain") else t("$n.body_with_buff", "buff" to t(buff)))
        }.toList()
    }.filter { it.at in from until until }
}

/** The soonest reminders of the next two weeks. */
fun plan(config: ReminderConfig, schedule: Schedule, now: Long): List<Reminder> {
    if (!config.enabled) return emptyList()
    return config.rules.filterValues { it.enabled }.flatMap { (rotation, rule) ->
        starts(rotation, rule, schedule, now, now + PLAN_DAYS * DAY).flatMap { start ->
            listOfNotNull(
                start.lead(rule.lead).let { (title, body) -> Reminder(reminderId("${start.key}:lead:${rule.lead}"), start.at - rule.lead * 60L, title, body) },
                if (rule.onTime) start.now().let { (title, body) -> Reminder(reminderId("${start.key}:start"), start.at, title, body) } else null,
            )
        }
    }.filter { it.at > now + 5 }.sortedBy { it.at }.distinctBy { it.id }.take(MAX_PENDING)
}
