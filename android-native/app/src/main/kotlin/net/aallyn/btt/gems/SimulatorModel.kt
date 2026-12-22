package net.aallyn.btt.gems

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import net.aallyn.btt.Core
import net.aallyn.btt.Notices
import net.aallyn.btt.reason
import net.aallyn.btt.t
import org.json.JSONArray
import org.json.JSONObject

private const val S = "gems.gem_simulator"

/** What the forge is asked for. Null leaves the choice to core. */
data class Recipe(
    val type: Int? = null,
    val tier: Int? = null,
    val element: Int? = null,
    val restriction: Int? = null,
    val level: Int = 1,
    val augment: Int = 0,
    val random: Boolean = true,
) {
    fun payload(): JSONObject = JSONObject().put("level", level).apply {
        type?.let { put("type", it) }
        tier?.let { put("tier", it) }
        element?.let { put("element", it) }
        restriction?.takeIf { type == 1 }?.let { put("restriction", it) }
        if (!random) put("augmentation", augment / 100.0)
    }
}

sealed interface Upgrade {
    data class Augment(val id: Int) : Upgrade
    data object Spark : Upgrade
    data object Flare : Upgrade
}

enum class Busy { Forging, Leveling, Upgrading, Syncing }

/** The gem being moved. `from` is null for one that is in no slot. */
class Move(val from: Spot?)

class SimulatorModel(private val scope: CoroutineScope) {
    var lookups by mutableStateOf<Lookups?>(null)
        private set

    /** Null until the saved gems are read, and nothing is saved before then. */
    var storage by mutableStateOf<GemStorage?>(null)
        private set
    var failure by mutableStateOf<String?>(null)
        private set
    var recipe by mutableStateOf(Recipe())
    var stat by mutableStateOf(0)
    var upgrade by mutableStateOf<Upgrade?>(null)
    var busy by mutableStateOf<Busy?>(null)
        private set
    var move by mutableStateOf<Move?>(null)
        private set

    /** Whether the gem being worked on is shown, on a page too narrow to always show it. */
    var showing by mutableStateOf(false)

    /** Why the last upgrade did not work, shown with the gem. */
    var refused by mutableStateOf<String?>(null)
        private set

    private var opening: Job? = null
    private val saves = Channel<JSONObject>(Channel.CONFLATED)

    init {
        scope.launch {
            for (snapshot in saves) {
                try {
                    Core.done("save_gem_storage", snapshot)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    problem(e.message ?: e.toString())
                }
            }
        }
    }

    fun open() {
        if (storage != null || opening?.isActive == true) return
        failure = null
        opening = scope.launch {
            try {
                val tables = lookups ?: Lookups.load().also { lookups = it }
                storage = GemStorage.read(Core.request("load_gem_storage"), tables.elements.map { it.first })
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                failure = e.message ?: e.toString()
            }
        }
    }

    private fun change(next: GemStorage) {
        storage = next
        saves.trySend(next.json())
    }

    fun toggle(element: Int, on: Boolean) = storage?.let { change(it.copy(toggles = it.toggles + (element.toString() to on))) }

    fun tap(spot: Spot) {
        val held = storage ?: return
        val moving = move
        if (moving == null) {
            val gem = held.at(spot) ?: return
            return select(held, gem, spot)
        }
        val placed = try {
            held.place(moving.from, spot)
        } catch (e: Refusal) {
            return problem(explain(e))
        }
        move = null
        if (placed === held) return
        change(placed)
        // A gem pushed out of its slot is in none, so it is shown rather than lost from view.
        if (placed.selected != null && placed.source == null && !placed.stored) select(placed, placed.selected, null)
    }

    private fun select(held: GemStorage, gem: JSONObject, source: Spot?) {
        if (!gem.sameGem(held.selected)) {
            upgrade = null
            stat = 0
        }
        refused = null
        storage = held.copy(selected = gem, source = source)
        showing = true
    }

    fun startMove() {
        val held = storage ?: return
        if (held.selected == null) return
        showing = false
        move = Move(held.source)
    }

    fun cancelMove() {
        move = null
    }

    fun trash() {
        val held = storage ?: return
        val spot = move?.from
        move = null
        showing = false
        change(held.trash(spot))
        Notices.show(t("$S.gem_deleted"))
    }

    fun forge() = work(Busy.Forging, { problem(t("$S.could_not_generate_gem_error", "error" to it)) }) {
        val gem = Core.request("create_gem", recipe.payload()).getJSONObject("gem")
        storage?.let { select(it, gem, null) }
    }

    fun levelUp() {
        val gem = storage?.selected ?: return
        work(Busy.Leveling, { refused = t("$S.could_not_level_up_gem_error", "error" to it) }) { keep(Core.request("level_up_gem", gem)) }
    }

    fun applyUpgrade() {
        val gem = storage?.selected ?: return
        val chosen = upgrade ?: return
        val type = gem.getJSONArray("stats").getJSONObject(stat).getInt("type")
        work(Busy.Upgrading, { refused = t("$S.action_failed_error", "error" to it) }) {
            keep(
                when (chosen) {
                    is Upgrade.Augment -> Core.request("augment_gem", gem, type, chosen.id)
                    Upgrade.Spark -> Core.request("spark_gem", gem, type)
                    Upgrade.Flare -> Core.request("flare_gem", gem, type)
                },
            )
        }
    }

    private fun keep(reply: JSONObject) {
        val held = storage ?: return
        val next = held.update(listOf(reply.getJSONObject("gem")))
        if (held.stored) change(next) else storage = next
    }

    fun store() {
        val held = storage ?: return
        val gem = held.selected ?: return
        val free = held.inventory.indexOfFirst { it == null }
        if (free < 0) {
            refused = t("$S.inventory_is_full")
            return
        }
        val spot = Spot(Pane.Inventory, free)
        change(held.with(spot, gem).copy(source = spot))
    }

    fun sync() = work(Busy.Syncing, ::problem) {
        val gems = storage?.let { (it.inventory + it.equipped).filterNotNull() }.orEmpty()
        val fresh = Core.request("mass_update_gems", JSONArray(gems)).getJSONArray("gems").objects()
        storage?.let { change(it.update(fresh)) }
        Notices.show(t("$S.gems_synced_with_backend"))
    }

    private fun work(kind: Busy, failed: (String) -> Unit, task: suspend () -> Unit) {
        if (busy != null) return
        busy = kind
        refused = null
        scope.launch {
            try {
                task()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                failed(e.reason)
            } finally {
                busy = null
            }
        }
    }

    private fun explain(e: Refusal): String = when (e) {
        is Refusal.Element -> t("$S.requires_element", "element" to t(lookups?.elements?.named(e.element).orEmpty()))
        is Refusal.Type -> t("$S.requires_type_gem", "type" to t(lookups?.types?.named(e.type).orEmpty()))
        is Refusal.Ability -> t("$S.cannot_equip_multiple_empowered_gems_wit_a8e37a")
    }

    private fun problem(text: String) = Notices.show(text, error = true)
}
