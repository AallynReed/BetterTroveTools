package net.aallyn.btt.settings

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import net.aallyn.btt.App
import net.aallyn.btt.Notices
import net.aallyn.btt.Settings
import net.aallyn.btt.t

class SettingsModel {
    fun resetTips() {
        Settings.resetTips()
        App.gems.builds.showTips()
        Notices.show(t("settings.onboarding_tips_have_been_reset_they_wil_dbc086"))
    }
}
