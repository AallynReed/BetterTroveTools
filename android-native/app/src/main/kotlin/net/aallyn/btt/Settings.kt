package net.aallyn.btt

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject

/**
 * The one copy of core's settings. `save_settings` replaces the whole file, so every change goes
 * through here. Main thread only.
 */
object Settings {
    private var raw = JSONObject()
    private var dirty = false
    private var pending: Job? = null
    private val saving = Mutex()

    var accent by mutableStateOf(DEFAULT_ACCENT)
        private set
    var uiScale by mutableStateOf(1f)
        private set

    var font by mutableStateOf("system")
        private set

    /** Counts changes, so what reads `raw` while drawing draws again. */
    private var revision by mutableIntStateOf(0)

    const val DEFAULT_ACCENT = "#5ec6ff"

    val locale: String get() = raw.optString("locale").ifEmpty { "en_US" }

    suspend fun load() {
        raw = Core.request("get_settings", false)
        publish()
    }

    fun has(key: String): Boolean = raw.has(key)

    fun pref(key: String): Any? = raw.optJSONObject("ui_preferences")?.opt(key)

    fun flag(key: String, default: Boolean): Boolean = revision.let { raw.opt(key) as? Boolean ?: default }

    /** A copy of the saved reminders, empty when there are none. */
    fun notifications(): JSONObject = revision.let { JSONObject((raw.optJSONObject("notifications") ?: JSONObject()).toString()) }

    fun set(key: String, value: Any) {
        raw.put(key, value)
        changed()
    }

    fun setPref(key: String, value: Any) {
        val prefs = raw.optJSONObject("ui_preferences") ?: JSONObject().also { raw.put("ui_preferences", it) }
        prefs.put(key, value)
        changed()
    }

    /** Drops the preferences that remember which tips were seen. */
    fun resetTips() {
        val prefs = raw.optJSONObject("ui_preferences") ?: return
        prefs.keys().asSequence().filter { it.startsWith("onboarding_") || it.startsWith("hint_") }.toList().forEach(prefs::remove)
        changed()
    }

    /** Writes a waiting change now, for when the app leaves the screen. */
    fun flush() {
        if (!dirty) return
        pending?.cancel()
        pending = App.scope.launch { save() }
    }

    private fun publish() {
        accent = raw.optString("accent_color").ifEmpty { DEFAULT_ACCENT }
        font = raw.optString("app_font").ifEmpty { "system" }
        revision++
        uiScale = raw.optDouble("ui_scale", 1.0).coerceIn(0.7, 1.5).toFloat()
    }

    private fun changed() {
        publish()
        dirty = true
        pending?.cancel()
        pending = App.scope.launch {
            delay(300)
            save()
        }
    }

    private suspend fun save() = saving.withLock {
        val snapshot = JSONObject(raw.toString())
        dirty = false
        try {
            Core.request("save_settings", snapshot)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            dirty = true
            Notices.show(e.message ?: e.toString(), error = true)
        }
    }
}
