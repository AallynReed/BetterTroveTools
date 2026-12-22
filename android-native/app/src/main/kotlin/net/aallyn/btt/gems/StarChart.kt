package net.aallyn.btt.gems

import java.util.Base64
import kotlin.math.hypot
import org.json.JSONObject

class At(val x: Float, val y: Float)

enum class NodeKind(val radius: Float) { Root(14f), Minor(8f), Major(13f) }

class NodeStat(val name: String, val value: Double, val percentage: Boolean)

class StarNode(
    val index: Int,
    val path: String,
    val kind: NodeKind,
    val type: String,
    val title: String,
    val description: String,
    val stats: List<NodeStat>,
    val abilities: List<String>,
    val obtainables: List<String>,
    val overwrites: List<String>,
    val constellation: Int,
    val parent: Int?,
    val at: At?,
) {
    val children = mutableListOf<Int>()
}

/** `node` is the child a link leads to, or null for a link from the centre. */
class Link(val from: At, val to: At, val node: Int?)

enum class Click { On, Off, Limit }

class Total(val name: String, val percentage: Boolean, val value: Double)

class Summary(val stats: List<Total>, val abilities: List<String>, val obtainables: List<Pair<String, Int>>)

class Curve(val from: At, val control: At, val to: At, val tip: Boolean)

/**
 * The star chart as native/src/pages/gems_and_builds/chart.rs and the web build it. A selection is
 * the chosen nodes in the order they were added.
 */
class StarChart(data: JSONObject, originX: Double, originY: Double) {
    private val all = mutableListOf<StarNode>()
    private val byPath = HashMap<String, Int>()
    private val lines = mutableListOf<Link>()

    val nodes: List<StarNode> get() = all
    val links: List<Link> get() = lines
    val origin: At

    /** Nodes sorted by path. A node's place here is its id in a build code. */
    val selectable: List<Int>
    private val codeId: Map<Int, Int>

    init {
        fun place(x: Double, y: Double) = At((originX + (x - originX) * SPACING).toFloat(), (originY + (y - originY) * SPACING + LIFT).toFloat())
        origin = place(originX, originY)
        CONSTELLATIONS.forEachIndexed { i, name ->
            val root = data.optJSONObject(name) ?: return@forEachIndexed
            val at = all[add(root, i, null, ::place)].at
            if (at != null) lines += Link(origin, at, null)
        }
        check(all.isNotEmpty()) { "get_calculated_star_chart returned no constellations" }
        selectable = all.filter { it.kind != NodeKind.Root }.sortedBy { it.path }.map { it.index }
        codeId = selectable.withIndex().associate { (id, node) -> node to id }
    }

    private fun add(star: JSONObject, constellation: Int, parent: Int?, place: (Double, Double) -> At): Int {
        val index = all.size
        val type = star.optString("Type")
        val coords = star.optJSONArray("Coords")
        val node = StarNode(
            index = index,
            path = star.getString("Path"),
            kind = when (type) {
                "Root" -> NodeKind.Root
                "Major" -> NodeKind.Major
                else -> NodeKind.Minor
            },
            type = type,
            title = star.text("Name").ifEmpty { star.text("Constellation") },
            description = star.text("Description"),
            stats = star.optJSONArray("Stats").objects().map { NodeStat(it.optString("name"), it.optDouble("value", 0.0), it.optBoolean("percentage")) },
            abilities = star.optJSONArray("Abilities").strings(),
            obtainables = star.optJSONArray("Obtainables").strings(),
            overwrites = star.optJSONArray("Overwrites").strings(),
            constellation = constellation,
            parent = parent,
            at = coords?.let { place(it.getDouble(0), it.getDouble(1)) },
        )
        all += node
        byPath[node.path] = index
        star.optJSONArray("Stars").objects().forEach {
            val child = add(it, constellation, index, place)
            node.children += child
            val to = all[child].at
            if (node.at != null && to != null) lines += Link(node.at, to, child)
        }
        return index
    }

    fun find(path: String): Int? = byPath[path]

    private fun findSelectable(path: String): Int? = find(path)?.takeIf { all[it].kind != NodeKind.Root }

    private fun parentSelectable(node: Int): Int? = all[node].parent?.takeIf { all[it].kind != NodeKind.Root }

    // Build codes

    fun encode(selection: Set<Int>): String {
        val ends = selection.filter { node -> selection.none { it != node && all[it].path.startsWith("${all[node].path}.") } }
        val ids = ends.map { codeId.getValue(it) }.sorted()
        if (ids.isEmpty()) return ""
        return PREFIX + Base64.getUrlEncoder().withoutPadding().encodeToString(ByteArray(ids.size) { ids[it].toByte() })
    }

    private fun expand(start: Int, into: LinkedHashSet<Int>) {
        var node: Int? = start
        while (node != null && into.add(node)) node = parentSelectable(node)
    }

    /** An old short token such as `cb0a1`. */
    private fun compact(token: String): Int? {
        val text = token.trim().lowercase()
        val root = when (text.firstOrNull()) {
            'c' -> "combat"
            'g' -> "gathering"
            'p' -> "pve"
            else -> return null
        }
        return findSelectable((listOf(root) + steps.findAll(text.drop(1)).map { it.value }).joinToString("."))
    }

    /** The browser's `atob`: spaces dropped, padding optional, null for anything else. */
    private fun decode64(text: String): ByteArray? {
        val kept = text.filterNot { it in " \t\n\u000c\r" }
        val bare = if (kept.length % 4 == 0) kept.removeSuffix("=").removeSuffix("=") else kept
        return try {
            Base64.getDecoder().decode(bare)
        } catch (e: IllegalArgumentException) {
            null
        }
    }

    fun decode(code: String): Set<Int> {
        val text = code.trim()
        val found = LinkedHashSet<Int>()
        if (text.startsWith(PREFIX) || text.startsWith("v2:")) {
            val payload = text.substringAfter(':')
            if ('|' in payload) {
                payload.split('|').mapNotNull(::compact).forEach { expand(it, found) }
            } else {
                decode64(payload.replace('-', '+').replace('_', '/'))?.forEach { byte -> selectable.getOrNull(byte.toInt() and 0xff)?.let { expand(it, found) } }
            }
        } else if (text.isNotEmpty()) {
            decode64(text)?.toString(Charsets.ISO_8859_1)?.split('$')?.mapNotNull { findSelectable(it.trim()) }?.let(found::addAll)
        }
        return found
    }

    /** The same text for any two codes that name the same nodes. */
    fun normalize(code: String): String = decode(code).map { all[it].path }.sorted().joinToString("$")

    /** The selection a code names and how many nodes were left out, or null when it names none. */
    fun load(code: String, limit: Int): Pair<Set<Int>, Int>? {
        val paths = decode(code).sortedBy { node -> all[node].path.count { it == '.' } }
        if (paths.isEmpty()) return null
        return paths.take(limit).toCollection(LinkedHashSet()) to maxOf(0, paths.size - limit)
    }

    // Selection

    fun click(node: Int, selection: Set<Int>, limit: Int): Pair<Set<Int>, Click> {
        if (node in selection) return deselect(node, selection) to Click.Off
        val add = generateSequence(node, ::parentSelectable).takeWhile { it !in selection }.toList()
        return if (selection.size + add.size > limit) selection to Click.Limit else selection + add to Click.On
    }

    fun deselect(node: Int, selection: Set<Int>): Set<Int> {
        val gone = HashSet<Int>()
        fun drop(at: Int) {
            gone += at
            all[at].children.forEach(::drop)
        }
        drop(node)
        return selection - gone
    }

    /** Adds a constellation's nodes, or every node. True when the limit left some out. */
    fun selectAll(constellation: Int?, selection: Set<Int>, limit: Int): Pair<Set<Int>, Boolean> {
        val more = all.filter { it.kind != NodeKind.Root && (constellation == null || it.constellation == constellation) && it.index !in selection }.map { it.index }
        val room = maxOf(0, limit - selection.size)
        return selection + more.take(room) to (more.size > room)
    }

    fun overwritten(selection: Set<Int>): Set<Int> = selection.flatMap { all[it].overwrites }.mapNotNull(::find).toSet()

    fun summary(selection: Set<Int>): Summary {
        val replaced = overwritten(selection)
        val active = selection.filter { it !in replaced }.map { all[it] }
        val stats = LinkedHashMap<Pair<String, Boolean>, Double>()
        active.forEach { node -> node.stats.forEach { stats.merge(it.name to it.percentage, it.value, Double::plus) } }
        val obtainables = LinkedHashMap<String, Int>()
        active.forEach { node -> node.obtainables.forEach { obtainables.merge(it, 1, Int::plus) } }
        return Summary(stats.map { (key, value) -> Total(key.first, key.second, value) }, active.flatMap { it.abilities }, obtainables.toList())
    }

    // Drawing

    /** Selected nodes that replace another selected node and are not replaced themselves. */
    fun tips(selection: Set<Int>): Set<Int> {
        val replaced = selection.flatMap { replaces(it, selection) }.toSet()
        return selection.filterTo(HashSet()) { it !in replaced && replaces(it, selection).isNotEmpty() }
    }

    private fun replaces(node: Int, selection: Set<Int>) = all[node].overwrites.mapNotNull(::find).filter { it in selection }

    fun curves(selection: Set<Int>): List<Curve> {
        val tips = tips(selection)
        return selection.flatMap { to ->
            val direct = replaces(to, selection)
            direct.filter { from -> direct.none { it != from && all[from].path in all[it].overwrites } }.mapNotNull { curve(all[it], all[to], to in tips) }
        }
    }

    /** Bends the curve to the side that passes further from other nodes and links. */
    private fun curve(from: StarNode, to: StarNode, tip: Boolean): Curve? {
        val a = from.at ?: return null
        val b = to.at ?: return null
        val dx = (b.x - a.x).toDouble()
        val dy = (b.y - a.y).toDouble()
        val distance = hypot(dx, dy).let { if (it == 0.0) 1.0 else it }
        val bend = (distance * 0.2).coerceIn(30.0, 72.0)
        val (controlX, controlY) = listOf(-1, 1).map { side ->
            (a.x + b.x) / 2.0 - dy / distance * bend * side to (a.y + b.y) / 2.0 + dx / distance * bend * side
        }.minBy { (cx, cy) ->
            var score = -hypot(cx - origin.x, cy - origin.y) * 0.02
            for (step in 1..11) {
                val t = step / 12.0
                val m = 1 - t
                val x = m * m * a.x + 2 * m * t * cx + t * t * b.x
                val y = m * m * a.y + 2 * m * t * cy + t * t * b.y
                for (node in all) {
                    if (node.kind == NodeKind.Root || node === from || node === to || node.at == null) continue
                    val gap = node.kind.radius + 8 - hypot(x - node.at.x, y - node.at.y)
                    if (gap > 0) score += gap * 10
                }
                for (link in lines) {
                    if (link.node == from.index || link.node == to.index) continue
                    val gap = 10 - segmentDistance(x, y, link)
                    if (gap > 0) score += gap * 4
                }
            }
            score
        }
        return Curve(a, At(controlX.toFloat(), controlY.toFloat()), b, tip)
    }

    private fun segmentDistance(x: Double, y: Double, link: Link): Double {
        val dx = (link.to.x - link.from.x).toDouble()
        val dy = (link.to.y - link.from.y).toDouble()
        val length = dx * dx + dy * dy
        val t = if (length == 0.0) 0.0 else (((x - link.from.x) * dx + (y - link.from.y) * dy) / length).coerceIn(0.0, 1.0)
        return hypot(x - (link.from.x + t * dx), y - (link.from.y + t * dy))
    }

    companion object {
        val CONSTELLATIONS = listOf("Combat", "Gathering", "Pve")
        private const val PREFIX = "SC:"
        private const val SPACING = 0.92
        private const val LIFT = -130.0
        private val steps = Regex("[a-z]+|[0-9]+")
    }
}
