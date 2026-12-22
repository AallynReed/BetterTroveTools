package net.aallyn.btt.home

import java.time.DateTimeException
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.temporal.ChronoUnit
import net.aallyn.btt.gems.objects
import net.aallyn.btt.gems.strings
import net.aallyn.btt.gems.text
import net.aallyn.btt.t
import org.json.JSONArray
import org.json.JSONObject

/** Home's rotations as core hands them over, and what web/js/home.js works out from them. Times are Unix seconds. */
const val HOUR = 3600L
const val DAY = 86_400L
const val URGENT = 2 * HOUR

/** The server day starts at 11:00 UTC. */
val TroveZone: ZoneId = ZoneOffset.ofHours(-11)

data class Biome(val name: String, val finalName: String, val icon: String)

data class Rotation(val start: Long, val end: Long, val biomes: List<Biome>)

data class Cycle(val current: Rotation?, val ahead: List<Rotation>)

data class Buff(val name: String, val color: String, val emoji: String, val icon: String, val banner: String, val weekday: String, val basic: List<String>, val patron: List<String>)

data class Merchant(val active: Boolean, val time: String, val action: String, val state: String)

data class Harvest(val name: String, val start: Long, val end: Long, val ready: Boolean = false)

data class Gardening(val twoDay: Harvest, val threeDay: Harvest, val ahead: List<Harvest>)

data class Server(val daily: Buff, val weekly: Buff, val corruxion: Merchant, val fluxion: Merchant)

data class Schedules(val server: Server? = null, val d15: Cycle? = null, val mana: Cycle? = null, val stampy: Cycle? = null, val gardening: Gardening? = null)

internal fun rotation(o: JSONObject) = Rotation(o.getLong("start"), o.getLong("end"), o.getJSONArray("biomes").objects().map { Biome(it.getString("name"), it.getString("final_name"), it.getString("icon")) })

internal fun cycle(o: JSONObject, ahead: String) = Cycle(o.optJSONObject("current")?.let(::rotation), o.getJSONArray(ahead).objects().map(::rotation))

internal fun buff(o: JSONObject): Buff {
    val all = o.optJSONArray("buffs")
    return Buff(
        o.getString("name"), o.getString("color"), o.text("emoji"), o.text("icon"), o.text("banner"), o.text("weekday"),
        (o.optJSONArray("normal_buffs") ?: all).strings(), (o.optJSONArray("premium_buffs") ?: all).strings(),
    )
}

private fun merchant(o: JSONObject) = Merchant(o.getBoolean("active"), o.getString("time_str"), o.getString("action"), o.text("state"))

internal fun server(o: JSONObject) = o.getJSONObject("merchants").let { Server(buff(o.getJSONObject("daily")), buff(o.getJSONObject("weekly")), merchant(it.getJSONObject("corruxion")), merchant(it.getJSONObject("fluxion"))) }

internal fun gardening(o: JSONObject): Gardening {
    fun plants(key: String, name: String) = o.getJSONObject(key).let { Harvest(name, it.getLong("start"), it.getLong("end"), it.getBoolean("active")) }
    return Gardening(plants("two_day", TWO_DAY), plants("three_day", THREE_DAY), o.getJSONArray("future").objects().map { Harvest(it.getString("name"), it.getLong("start"), it.getLong("end")) })
}

/** An ISO time from the API. */
fun parseTime(s: String): Long? = try {
    if (s.isBlank()) null else OffsetDateTime.parse(s.trim().replace(' ', 'T')).toEpochSecond()
} catch (e: DateTimeException) {
    try {
        LocalDateTime.parse(s.trim().replace(' ', 'T')).atZone(ZoneId.systemDefault()).toEpochSecond()
    } catch (e: DateTimeException) {
        null
    }
}

fun countdown(target: Long, now: Long): String {
    val left = (target - now).coerceAtLeast(0)
    val days = left / DAY
    val hours = left % DAY / HOUR
    val minutes = left % HOUR / 60
    fun part(token: String, n: Long) = t(token, "count" to n.toString())
    return when {
        days > 0 -> listOfNotNull(part("home.count_days", days), if (hours > 0) part("home.count_hours", hours) else null)
        hours > 0 -> listOfNotNull(part("home.count_hours", hours), if (minutes > 0) part("common.count_minutes", minutes) else null)
        else -> listOf(part("common.count_minutes", minutes))
    }.joinToString(" ")
}

fun inTime(token: String, target: Long, now: Long): String = t(token, "time" to countdown(target, now))

/** A line with one bold run. */
data class Timed(val before: String, val bold: String, val after: String = "")

fun timed(token: String, bold: String, lead: String = ""): Timed {
    val line = t(token)
    val at = line.indexOf("{time}")
    return if (at < 0) Timed(lead + line, "") else Timed(lead + line.take(at), bold, line.drop(at + "{time}".length))
}

private fun nextEvery(first: Long, every: Long, now: Long) = first + (Math.floorDiv(now - first, every) + 1) * every

fun nextReset(now: Long): Long = nextEvery(11 * HOUR, DAY, now)

/** Mondays. */
fun nextWeek(now: Long): Long = nextEvery(4 * DAY + 11 * HOUR, 7 * DAY, now)

enum class Kind { Corruxion, Fluxion, Stampy, D15, Gardening, Mana }

data class Card(val kind: Kind, val name: String, val color: Long, val active: Boolean, val status: String, val time: Timed, val biomes: List<Biome> = emptyList(), val end: Long? = null, val urgent: Boolean = false)

private const val TWO_DAY = "2-day plants"
private const val THREE_DAY = "3-day plants"

/** D15 first, then what is active now. The one that leaves soonest within two hours is urgent. */
fun cards(s: Schedules, now: Long): List<Card> {
    fun state(active: Boolean) = if (active) "ACTIVE" else "AWAY"
    fun merchant(kind: Kind, m: Merchant, name: String, color: Long) = Card(kind, name, color, m.active, state(m.active), Timed("${t(m.action)} ", m.time))
    val cards = listOfNotNull(
        s.server?.corruxion?.let { merchant(Kind.Corruxion, it, "Corruxion", 0xFF9C27B0) },
        s.server?.fluxion?.let { merchant(Kind.Fluxion, it, if (it.active) t("home.fluxion_state", "state" to t(it.state)) else "Fluxion", 0xFF4FC3F7) },
        s.stampy?.current?.let {
            val here = now >= it.start && now < it.end
            val time = if (here) timed("home.leaves_in_time", countdown(it.end, now)) else timed("home.arrives_in_time", countdown(it.start, now))
            Card(Kind.Stampy, "Stampy", 0xFFFF9800, here, state(here), time, it.biomes, if (here) it.end else null)
        },
        s.d15?.current?.let { Card(Kind.D15, t("D15 Biomes"), 0xFF4CAF50, true, "ACTIVE", timed("home.ends_in_time", countdown(it.end, now)), it.biomes, it.end) },
        s.gardening?.let { gardeningCard(it, now) },
        s.mana?.current?.let { Card(Kind.Mana, t("Wild Trovian Mana"), 0xFF00BCD4, true, "ACTIVE", timed("home.ends_in_time", countdown(it.end, now)), it.biomes, it.end) },
    ).sortedWith(compareBy({ it.kind != Kind.D15 }, { !it.active }))
    val soonest = cards.filter { it.active }.mapNotNull { it.end }.filter { it > now && it - now <= URGENT }.minOrNull() ?: return cards
    return cards.map { if (it.active && it.end == soonest) it.copy(urgent = true) else it }
}

private fun gardeningCard(g: Gardening, now: Long): Card {
    val ready = listOf(g.twoDay, g.threeDay).filter { it.ready }
    if (ready.isEmpty()) {
        val sooner = minOf(g.twoDay.start, g.threeDay.start)
        val lead = when {
            g.twoDay.start == g.threeDay.start -> "${t("home.2_day_plants")} & ${t("home.3_day_plants")} - "
            sooner == g.twoDay.start -> "${t(TWO_DAY)} - "
            else -> "${t(THREE_DAY)} - "
        }
        return Card(Kind.Gardening, t("home.gardening_cycles"), 0xFF8BC34A, false, "GROWING", timed("home.starts_in_time", countdown(sooner, now), lead))
    }
    val end = ready.minOf { it.end }
    val color = if (ready.size == 2) 0xFFFF9800 else harvestColor(ready[0].name)
    return Card(Kind.Gardening, ready.joinToString(" & ") { t(it.name) }, color, true, "HARVEST", timed("home.ends_in_time", countdown(end, now)), end = end)
}

fun harvestColor(name: String): Long = if ('3' in name) 0xFF4CAF50 else 0xFF8BC34A

fun departing(cards: List<Card>, now: Long): Card? = cards.filter { it.active && it.end != null && it.end > now }.minByOrNull { it.end!! }

/** `start` to `end` is this week, for when no item is known. */
data class ChaosItem(val name: String, val end: Long, val page: String, val blueprint: String, val image: String)

data class Chaos(val item: ChaosItem?, val start: Long, val end: Long) {
    fun known(now: Long) = item?.takeIf { it.end >= now }
}

const val CHAOS_BOX = "https://trovesaurus.com/data/catalog/item_chaos_box.png"

fun chaos(reply: JSONObject): Chaos {
    val week = reply.getJSONObject("fallback_times")
    val item = reply.optJSONObject("data")?.takeIf { it.optLong("end") > 0 }?.let { ChaosItem(it.text("name").ifEmpty { "Chaos Chest" }, it.getLong("end"), it.text("identifier"), it.text("blueprint"), it.text("image_url")) }
    return Chaos(item, week.getLong("start"), week.getLong("end"))
}

val ChaosItem.picture: String get() = image.ifEmpty { if (blueprint.isEmpty()) CHAOS_BOX else "https://trovesaurus.com/data/catalog/${blueprint.lowercase()}.png" }

/** Monday is 0. */
fun troveWeekday(now: Long): Int = Instant.ofEpochSecond(now).atZone(TroveZone).dayOfWeek.value - 1

/** Each of the next seven days with the rotations that touch it. */
fun byDay(all: List<Rotation>, now: Long, zone: ZoneId): List<Pair<Long, List<Rotation>>> {
    val today = Instant.ofEpochSecond(now).atZone(zone).toLocalDate()
    fun midnight(day: Long) = today.plusDays(day).atStartOfDay(zone).toEpochSecond()
    return (0L until 7).map { day -> midnight(day).let { from -> from to all.filter { it.start < midnight(day + 1) && it.end > from }.sortedBy { it.start } } }
}

data class Tool(val id: String, val label: String, val screen: String, val tab: String? = null)

const val SLOTS = 4

/** The part of home.js's catalog that Android has. */
val Tools = listOf(
    Tool("gems_and_builds:gem-builds", "Gem Builds", "gems_and_builds", "gem-builds"),
    Tool("gems_and_builds:star-chart", "Star Chart", "gems_and_builds", "star-chart"),
    Tool("gems_and_builds:gem-evaluator", "Gem Evaluator", "gems_and_builds", "gem-evaluator"),
    Tool("gems_and_builds:gem-simulator", "Gem Simulator", "gems_and_builds", "gem-simulator"),
    Tool("calculators", "Calculators", "calculators"),
)
private val defaultTools = listOf("gems_and_builds:gem-builds", "gems_and_builds:star-chart", "calculators")

/** The first tool of each visited screen, most visited first, then the defaults and the rest. */
fun mostVisited(visits: Map<String, Double>): List<String> {
    val visited = listOf("gems_and_builds", "calculators").filter { (visits[it] ?: 0.0) > 0 }.sortedByDescending { visits[it] }
    return (visited.map { screen -> Tools.first { it.screen == screen }.id } + defaultTools + Tools.map { it.id }).distinct().take(SLOTS)
}

enum class Section(val key: String) {
    Streams("streams"),
    News("news"),
    Rotations("rotations"),
}

fun sectionOrder(saved: List<String>): List<Section> = (saved.mapNotNull { key -> Section.entries.find { it.key == key } } + Section.entries).distinct()

/** Swaps `section` with the next shown one above (-1) or below (1). */
fun moved(order: List<Section>, section: Section, by: Int, shown: (Section) -> Boolean): List<Section> {
    val visible = order.filter(shown)
    val other = visible.getOrNull(visible.indexOf(section) + by) ?: return order
    return order.map { if (it == section) other else if (it == other) section else it }
}

data class Span(val kind: String, val start: Long, val end: Long, val name: String, val color: Long?, val icons: List<String>, val biomes: List<String>, val from: Float, val to: Float)

data class Track(val id: String, val name: String, val spans: List<Span>)

/** `first` is the day at 0. A span's `from` and `to` count days from it. */
class Timeline(val first: LocalDate, val zone: ZoneId, val tracks: List<Track>) {
    fun position(ts: Long): Float = Instant.ofEpochSecond(ts).atZone(zone).let { ChronoUnit.DAYS.between(first, it.toLocalDate()) + it.toLocalTime().toSecondOfDay() / DAY.toFloat() }
}

const val TIMELINE_DAYS = 730

private val trackKinds = listOf(
    Triple("weekly_buff", "Weekly Buffs", listOf("weekly_buff")),
    Triple("dragon_merchants", "Dragon Merchants", listOf("corruxion", "fluxion")),
    Triple("d15", "D15 Biomes", listOf("d15")),
    Triple("gardening_2", TWO_DAY, listOf("gardening_2")),
    Triple("gardening_3", THREE_DAY, listOf("gardening_3")),
    Triple("mana", "Wild Mana", listOf("mana")),
    Triple("stampy", "Stampy", listOf("stampy")),
)

fun timeline(events: JSONArray, now: Long, zone: ZoneId): Timeline {
    val empty = Timeline(Instant.ofEpochSecond(now).atZone(zone).toLocalDate().minusDays(365), zone, emptyList())
    val spans = events.objects().map {
        val (start, end) = it.getLong("start") to it.getLong("end")
        val color = it.text("color").removePrefix("#").takeIf { hex -> hex.length == 6 }?.toLongOrNull(16)
        Span(it.getString("type"), start, end, it.getString("name"), color, it.optJSONArray("icons").strings(), it.optJSONArray("biome_names").strings(), empty.position(start), empty.position(end))
    }.filter { it.to > 0 && it.from < TIMELINE_DAYS }.groupBy { it.kind }
    val tracks = trackKinds.map { (id, name, kinds) -> Track(id, name, kinds.flatMap { spans[it].orEmpty() }.sortedBy { it.start }) }
    return Timeline(empty.first, zone, tracks.filter { it.spans.isNotEmpty() })
}

/** The nearest one ahead, or the latest one before. */
fun Timeline.nearest(kind: String, now: Long): Span? {
    val all = tracks.flatMap { it.spans }.filter { it.kind == kind }
    return all.filter { it.start >= now }.minByOrNull { it.start } ?: all.maxByOrNull { it.start }
}

data class Giveaway(val open: Boolean, val title: String, val prize: String, val description: String, val entries: Long, val starts: Long, val ends: Long, val winner: String) {
    fun urgent(now: Long) = open && ends > 0 && ends - now <= URGENT
}

fun giveaway(o: JSONObject): Giveaway {
    val prize = o.text("prize_name")
    return Giveaway(
        o.text("status") == "open", o.text("title").ifEmpty { prize }, prize, o.text("description"), (o.opt("entry_count") as? Number)?.toLong() ?: 0,
        parseTime(o.text("starts_at")) ?: 0, parseTime(o.text("ends_at")) ?: 0, o.text("winner_username"),
    )
}

data class Article(val title: String, val url: String, val image: String, val category: String, val categories: List<String>, val author: String, val summary: String, val published: Long?)

fun article(o: JSONObject) = Article(
    o.text("title"), o.text("url"), o.text("image"), o.text("category"), o.optJSONArray("categories").strings(), o.text("author"), o.text("summary"), parseTime(o.text("published_at")),
)

private const val SHOP = "Shop Offers"

fun newsCategories(news: List<Article>, shop: Boolean): List<Pair<String, Int>> =
    news.flatMap { it.categories }.filter { it.isNotEmpty() && (shop || it != SHOP) }.groupingBy { it }.eachCount().toList().sortedByDescending { it.second }

/** `category` is null for all of them. */
fun shownNews(news: List<Article>, shop: Boolean, category: String?): List<Article> =
    news.filter { (shop || SHOP !in it.categories) && (category == null || category in it.categories) }.take(10)
