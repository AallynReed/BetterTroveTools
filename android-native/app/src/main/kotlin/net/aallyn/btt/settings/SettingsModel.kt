package net.aallyn.btt.settings

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import net.aallyn.btt.App
import net.aallyn.btt.Notices
import net.aallyn.btt.Settings
import net.aallyn.btt.t
import org.json.JSONObject

private const val STATE_KEY = "state_settings"

enum class SettingsTab(val key: String) { General("general"), Notifications("notifications") }

class SettingsModel {
    var tab by mutableStateOf(saved())
        private set

    fun select(next: SettingsTab) {
        if (next == tab) return
        tab = next
        Settings.setPref(STATE_KEY, JSONObject().put("activeTab", next.key))
    }

    private fun saved(): SettingsTab {
        val key = (Settings.pref(STATE_KEY) as? JSONObject)?.optString("activeTab")
        return SettingsTab.entries.firstOrNull { it.key == key } ?: SettingsTab.General
    }

    fun resetTips() {
        Settings.resetTips()
        App.gems.builds.showTips()
        Notices.show(t("settings.onboarding_tips_have_been_reset_they_wil_dbc086"))
    }
}
