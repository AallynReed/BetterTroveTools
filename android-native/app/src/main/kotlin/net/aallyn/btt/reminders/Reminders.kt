package net.aallyn.btt.reminders

import android.content.Context
import android.os.PowerManager
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.toArgb
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.aallyn.btt.Core
import net.aallyn.btt.Notices
import net.aallyn.btt.Settings
import net.aallyn.btt.reason
import net.aallyn.btt.t
import net.aallyn.btt.ui.parseHex
import org.json.JSONArray
import org.json.JSONObject

private const val TEST_DELAY = 10

/** What Android lets this app do in the background. */
data class Access(val notify: Boolean, val exact: Boolean, val battery: Boolean) {
    val full: Boolean get() = notify && exact && battery
}

/** Keeps Android's alarms in step with the reminder settings. Main thread only. */
class Reminders(private val context: Context, private val scope: CoroutineScope) {
    private val alarms = Alarms(context)
    private val work = Channel<Unit>(Channel.CONFLATED)
    private var waiting = mutableListOf<CompletableDeferred<Boolean>>()

    val config by derivedStateOf { ReminderConfig.of(Settings.notifications()) }
    var access by mutableStateOf<Access?>(null)
        private set
    var synced by mutableStateOf<Long?>(null)
        private set
    var biomes by mutableStateOf<List<String>>(emptyList())
        private set

    init {
        scope.launch {
            for (request in work) {
                val asked = waiting
                waiting = mutableListOf()
                val done = run()
                asked.forEach { it.complete(done) }
            }
        }
    }

    fun change(edit: ReminderConfig.() -> ReminderConfig) {
        val next = config.edit()
        if (next == config) return
        Settings.set("notifications", next.into(Settings.notifications()))
        sync()
    }

    fun change(rotation: Rotation, edit: Rule.() -> Rule) = change { copy(rules = rules + (rotation to rules.getValue(rotation).edit())) }

    fun sync() {
        work.trySend(Unit)
    }

    fun refresh() {
        val done = CompletableDeferred<Boolean>().also(waiting::add)
        sync()
        scope.launch { if (done.await()) Notices.show(t(if (alarms.allowed) "settings.notifications_refreshed" else "settings.notifications_permission_denied"), error = !alarms.allowed) }
    }

    /** Reads what the user may have changed in Android's own settings. */
    fun look() {
        val power = context.getSystemService(PowerManager::class.java)
        val next = Access(alarms.allowed, alarms.exact, power.isIgnoringBatteryOptimizations(context.packageName))
        val before = access
        access = next
        if (before != null && (before.notify != next.notify || before.exact != next.exact)) sync()
    }

    /** The biomes the d15 rotation goes through. */
    fun loadBiomes() {
        if (biomes.isNotEmpty()) return
        scope.launch {
            try {
                val slots = Core.request("get_d15_rotation").getJSONArray("rotations")
                biomes = (0 until slots.length()).flatMap { i -> slots.getJSONObject(i).getJSONArray("biomes").let { all -> (0 until all.length()).map { all.getJSONObject(it).getString("name") } } }.distinct().sorted()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Notices.show(e.reason, error = true)
            }
        }
    }

    fun test() {
        if (!alarms.allowed) return Notices.show(t("settings.notifications_permission_denied"), error = true)
        alarms.channel(t("settings.notifications"))
        val at = System.currentTimeMillis() / 1000 + TEST_DELAY
        alarms.arm(Reminder(reminderId("test:$at"), at, t("notifications.test.title"), t("notifications.test.body", "seconds" to "$TEST_DELAY")), tint())
        Notices.show(t("settings.notifications_test_sent", "seconds" to "$TEST_DELAY"))
    }

    private fun tint() = (parseHex(Settings.accent) ?: parseHex(Settings.DEFAULT_ACCENT)!!).toArgb()

    private suspend fun run(): Boolean = try {
        delay(300)
        val current = config
        val planned = current.enabled && alarms.allowed
        val tint = tint()
        val list = if (planned) withContext(Dispatchers.Default) { plan(current, schedule(), System.currentTimeMillis() / 1000) } else emptyList()
        if (planned) alarms.channel(t("settings.notifications"))
        synced = withContext(Dispatchers.IO) {
            alarms.replace(list, tint, if (planned) System.currentTimeMillis() else null)
            alarms.lastSynced()
        }
        true
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        android.util.Log.e("btt", "could not set the reminders", e)
        Notices.show(e.reason, error = true)
        false
    }

    private suspend fun schedule(): Schedule {
        val slots = PLAN_DAYS * 8
        return Schedule(
            Core.request("get_yearly_calendar_data").getJSONArray("events"),
            Core.request("get_d15_rotation", slots + 1).getJSONArray("rotations"),
            withContext(Dispatchers.IO) { JSONObject(context.assets.open("core/web/assets/data/daily_buffs.json").use { it.readBytes().decodeToString() }) },
        )
    }
}
