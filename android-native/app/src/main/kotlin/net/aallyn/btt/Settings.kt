package net.aallyn.btt

import androidx.compose.runtime.getValue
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

    const val DEFAULT_ACCENT = "#5ec6ff"

    val locale: String get() = raw.optString("locale").ifEmpty { "en_US" }

    suspend fun load() {
        raw = Core.request("get_settings", false)
        publish()
    }

    fun pref(key: String): Any? = raw.optJSONObject("ui_preferences")?.opt(key)

    fun set(key: String, value: Any) {
        raw.put(key, value)
        changed()
    }

    fun setPref(key: String, value: Any) {
        val prefs = raw.optJSONObject("ui_preferences") ?: JSONObject().also { raw.put("ui_preferences", it) }
        prefs.put(key, value)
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
